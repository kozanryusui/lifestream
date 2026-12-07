//! Simulates Hades's smoke pools and builds a particle birth for each puff.
//!
//! Each pool births puffs on its emitter frames and moves them with integer
//! native rules. [`Hades`](super::Hades) owns the pool state per invocation and
//! starts the births; each puff becomes a single-sprite particle whose path,
//! scale track and color track hold the simulated values for every draw.
//!
//! # Pools
//!
//! | Pool | Emits | Space | Motion and look |
//! | --- | --- | --- | --- |
//! | Circle | 54 frames from age 61 | Frame | Radial speed loses an eighth per frame; scale grows by 16. |
//! | Column | 20 frames per column | Frame | Radial speed loses an eighth per frame; scale shrinks by 8. |
//! | Summon | Ages 231 to the stop flag | Summon | Rises with growing gravity; colors from [`data::TINTS`]; scale shrinks. |
//! | Rising | 29 frames from age 347 | Summon | Rises against decaying gravity; red and blue trade shares; scale grows. |
//! | Force | 40 frames from age 377 | Summon | Follows the nearest [`data::FORCES`] source; red and blue trade shares. |
//!
//! # Coordinate space
//!
//! Native positions use the frame's axes, Y down. The summon space places
//! native point `p` at native `(0, -1665, 0) + 0.875 * p` in the frame; sprite
//! sizes keep their own scale. Bevy frame-local points are native
//! `(x, -y, -z) * 0.01`.
//!
//! # Draw order
//!
//! A puff draws before each update. Circle, column, summon and rising puffs
//! draw first on the frame after their birth frame; force puffs update before
//! each draw. A pool ends a frame's births when all of its records are live.

use super::{data, FIRST_SMOKE, FRAME_SLOT, SMOKE};
use crate::native::world;
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, ParticleIntegrator, ParticleRecipe, RadialSample, SpriteAngle,
    SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample,
    SpriteScale, SpriteTrack, TrackPlane,
};

use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Defines the native Y offset of the summon space.
const SUMMON_HEIGHT: i32 = -1665;

/// Defines the summon space's position multiplier, Q12 `0xe00 / 0x1000`.
const SUMMON_SCALE: f32 = 0.875;

/// Selects the transform that places a pool's native positions.
#[derive(Clone, Copy)]
pub(super) enum Space {
    /// Uses the frame's axes at native scale.
    Frame,
    /// Uses the frame's axes shifted and scaled as the summon model's space.
    Summon,
}

/// Selects a puff's raw request color for each draw.
#[derive(Clone)]
pub(super) enum Tint {
    /// Keeps a raw RGB triple for every draw.
    Fixed([i32; 3]),
    /// Lists a raw RGB triple per draw.
    Track(Vec<[i32; 3]>),
}

/// Stores a simulated puff for each of its draws.
pub(super) struct Puff {
    /// Native positions per draw in the pool's space.
    positions: Vec<IVec3>,
    /// Q12 sprite scales per draw.
    scales: Vec<i32>,
    /// Raw request colors per draw.
    tint: Tint,
    /// Sprite group of the first draw, in `0..16`; later draws step through the groups.
    first: usize,
    /// Transform of the native positions.
    space: Space,
}

impl Puff {
    /// Builds the particle birth that displays the puff, or `None` when it never draws.
    pub(super) fn birth(self) -> Option<EffectOperation> {
        let ticks = u16::try_from(self.positions.len())
            .ok()
            .filter(|ticks| (1..=4096).contains(ticks))?;
        let place = |point: &IVec3| {
            // Native Y down converts to Bevy Y up and native Z to Bevy -Z at 0.01.
            let local = world(*point);
            match self.space {
                Space::Frame => local,
                Space::Summon => {
                    Vec3::new(0.0, -SUMMON_HEIGHT as f32 * BATTLE_SCALE, 0.0) + local * SUMMON_SCALE
                }
            }
        };
        let path: Vec<Vec3> = self.positions.iter().map(place).collect();
        let start = *path.first()?;
        let size = *self.scales.first()?;
        if size <= 0 {
            return None;
        }
        let samples: Vec<SpriteSample> = self
            .scales
            .iter()
            .map(|scale| SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(*scale as f32 / size as f32),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            })
            .collect();
        let color = match &self.tint {
            Tint::Fixed(raw) => SpriteColor::Fixed {
                color: request(raw),
            },
            Tint::Track(raws) => SpriteColor::Track(raws.iter().map(request).collect()),
        };
        let asset = if self.first == 0 {
            SMOKE
        } else {
            FIRST_SMOKE + self.first - 1
        };
        Some(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
                playback: SpritePlayback::Cycle { ticks },
                color,
                anchor: EffectAnchor::frame(FRAME_SLOT, start),
                // Q12 0x1000 is the sprite table's own size.
                scale: SpriteScale::uniform(Q12(size).to_f32()),
                track: Some(Arc::new(SpriteTrack {
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                    plane: TrackPlane::Camera,
                })),
                ..SpriteRecipe::DEFAULT
            },
            integrator: ParticleIntegrator::AnchorPath(path.into()),
            ..ParticleRecipe::DEFAULT
        }))
    }
}

/// Converts a raw request RGB triple to a display color.
///
/// The channels convert by [`color::modulation`]; alpha is 1.
fn request(raw: &[i32; 3]) -> Vec4 {
    color::modulation_rgb(IVec3::from_array(*raw)).extend(1.0)
}

/// Returns the Q12 cosine and sine of a native angle in `0..0x1000`.
fn turn(angle: i32) -> (i32, i32) {
    let radians = Angle(angle).radians();
    (
        Q12::from_f32_round(radians.cos()).0,
        Q12::from_f32_round(radians.sin()).0,
    )
}

/// Tracks a pool's live records by the age of their last draw.
#[derive(Clone)]
pub(super) struct Pool {
    /// Invocation-owned last draw ages of the live records.
    live: Vec<u32>,
    /// Record count of the pool.
    capacity: usize,
}

impl Pool {
    /// Declares an empty pool with `capacity` records.
    pub(super) const fn new(capacity: usize) -> Self {
        Self {
            live: Vec::new(),
            capacity,
        }
    }

    /// Reports whether a puff that first draws at `age` finds a free record.
    fn free(&mut self, age: u32) -> bool {
        self.live.retain(|last| *last >= age);
        self.live.len() < self.capacity
    }

    /// Holds a record until the puff's last draw.
    fn hold(&mut self, age: u32, draws: usize) {
        self.live
            .push(age + u32::try_from(draws.max(1)).unwrap_or(u32::MAX) - 1);
    }
}

/// Holds a radial emitter's pool, birth count and speed base.
#[derive(Clone)]
pub(super) struct Spread {
    /// Invocation-owned records.
    pool: Pool,
    /// Births of the last emitter frame before the increment.
    count: i32,
    /// Native radial speed added to each birth's random speed; it falls by 8 per frame to 0.
    speed: i32,
}

impl Spread {
    /// Declares an emitter with its first count and speed base.
    pub(super) const fn new(count: i32, speed: i32) -> Self {
        Self {
            pool: Pool::new(300),
            count,
            speed,
        }
    }
}

/// Defines a radial smoke emitter's random ranges and scale rate.
pub(super) struct Burst {
    /// Native center X and Z.
    pub center: IVec2,
    /// Native center Y.
    pub height: i32,
    /// Random range subtracted from `height`.
    pub drop: i32,
    /// Native radius base and random range.
    pub radius: (i32, i32),
    /// Native speed base and random range per frame.
    pub speed: (i32, i32),
    /// Q12 scale base and random range, before the `0x1900` multiplier.
    pub scale: (i32, i32),
    /// Q12 scale change per frame.
    pub growth: i32,
    /// Births per frame after the increment.
    pub most: i32,
    /// Raw request gray of every draw.
    pub gray: i32,
}

/// Births a frame of a radial emitter whose puffs first draw at `age`.
///
/// The count grows by one per frame up to `burst.most`. Each puff starts on a
/// ring, moves outward with a speed that loses an eighth per frame and draws
/// for 16 frames.
pub(super) fn spread(
    emitter: &mut Spread,
    burst: &Burst,
    age: u32,
    random: &mut SmallRng,
) -> Vec<Puff> {
    emitter.count = emitter.count.min(burst.most - 1) + 1;
    let mut puffs = Vec::new();
    for _ in 0..emitter.count {
        if !emitter.pool.free(age) {
            break;
        }
        let (cos, sin) = turn(rand15(random) & 0xfff);
        let radius = burst.radius.0 + rand_mod(random, burst.radius.1);
        let mut position = IVec3::new(
            burst.center.x + Q12(cos).mul(radius),
            burst.height - rand_mod(random, burst.drop),
            burst.center.y - Q12(sin).mul(radius),
        );
        let speed = emitter.speed + burst.speed.0 + rand_mod(random, burst.speed.1);
        let mut velocity = IVec2::new(Q12(cos).mul(speed), -Q12(sin).mul(speed));
        let mut scale = Q12(0x1900).mul(rand_mod(random, burst.scale.1) + burst.scale.0);
        let (mut positions, mut scales) = (Vec::new(), Vec::new());
        for _ in 0..16 {
            positions.push(position);
            scales.push(scale);
            position.x += velocity.x;
            position.z += velocity.y;
            velocity -= velocity >> 3;
            scale += burst.growth;
        }
        emitter.pool.hold(age, positions.len());
        puffs.push(Puff {
            positions,
            scales,
            tint: Tint::Fixed([burst.gray; 3]),
            first: 0,
            space: Space::Frame,
        });
    }
    emitter.speed = (emitter.speed - 8).max(0);
    puffs
}

/// Births a frame of summon smoke whose puffs first draw at `age` and stop before `end`.
///
/// Each frame births 6 to 11 puffs. A puff rises with a gravity that grows
/// during its first five frames, shrinks by 8 to 23 per frame and keeps a
/// color from [`data::TINTS`].
pub(super) fn summon(pool: &mut Pool, age: u32, end: u32, random: &mut SmallRng) -> Vec<Puff> {
    let count = rand_mod(random, 6) + 6;
    let mut puffs = Vec::new();
    for _ in 0..count {
        if !pool.free(age) {
            break;
        }
        let (cos, sin) = turn(rand15(random) & 0xfff);
        let radius = rand_mod(random, 90) + 180;
        let mut position = IVec3::new(
            Q12(cos).mul(radius),
            -(rand_mod(random, 30) + 28),
            -Q12(sin).mul(radius),
        );
        let shrink = (rand15(random) & 15) + 8;
        let speed = rand_mod(random, 26) + 55;
        let mut velocity = IVec3::new(
            Q12(cos).mul(speed),
            -(rand_mod(random, 12) + 24),
            -Q12(sin).mul(speed),
        );
        let mut gravity = rand_mod(random, 6) + 4;
        let index = (rand15(random) & 15) as usize;
        let mut scale = Q12(0xe38).mul(rand_mod(random, 0x680) + 0x840);
        let raw = data::TINTS.get(index).map_or([0x80; 3], |words| {
            [
                i32::from(words[0]) & 0xff,
                i32::from(words[0]) >> 8 & 0xff,
                i32::from(words[1]) & 0xff,
            ]
        });
        let (mut positions, mut scales) = (Vec::new(), Vec::new());
        for frame in 0..16 {
            if age + frame >= end {
                break;
            }
            positions.push(position);
            scales.push(scale);
            position += velocity;
            velocity.x -= velocity.x >> 4;
            velocity.z -= velocity.z >> 4;
            scale -= shrink;
            velocity.y += gravity;
            if frame < 5 {
                gravity += 1;
            }
            if scale < 0 {
                break;
            }
        }
        pool.hold(age, positions.len());
        puffs.push(Puff {
            positions,
            scales,
            tint: Tint::Fixed(raw),
            first: 0,
            space: Space::Summon,
        });
    }
    puffs
}

/// Moves red and blue shares by `step` and flips the direction when a share falls below zero.
fn trade(color: &mut IVec2, step: i32, toward_red: &mut bool) {
    if *toward_red {
        color.x += step;
        color.y -= step;
        if color.y < 0 {
            color.y = 0;
            *toward_red = false;
        }
    } else {
        color.x -= step;
        color.y += step;
        if color.x < 0 {
            color.x = 0;
            *toward_red = true;
        }
    }
}

/// Returns the raw request color of red and blue shares.
fn shares(color: &IVec2) -> [i32; 3] {
    // The shares pack as two 16-bit words, so the red word's high byte is green.
    [color.x & 0xff, color.x >> 8 & 0xff, color.y & 0xff]
}

/// Births a frame of rising smoke whose puffs first draw at `age` and stop before `end`.
///
/// `frame` is the emitter frame and `extra` its random part of the count,
/// drawn before the births. Each puff draws for up to 24 frames.
pub(super) fn rising(
    pool: &mut Pool,
    frame: i32,
    extra: i32,
    age: u32,
    end: u32,
    random: &mut SmallRng,
) -> Vec<Puff> {
    let count = ((59 - frame) / 6 + extra).max(10);
    let mut puffs = Vec::new();
    for _ in 0..count {
        if !pool.free(age) {
            break;
        }
        let (cos, sin) = turn(rand15(random) & 0xfff);
        let radius = rand_mod(random, 400) + 60;
        let mut position = IVec3::new(
            Q12(cos).mul(radius),
            -(rand_mod(random, 110) + 35),
            -Q12(sin).mul(radius),
        );
        let growth = (rand15(random) & 15) + 32;
        let speed = rand_mod(random, 80) + 115;
        let mut velocity = IVec3::new(
            Q12(cos).mul(speed),
            -(rand_mod(random, 150) + 400),
            -Q12(sin).mul(speed),
        );
        let mut gravity = rand_mod(random, 14) + 28;
        let step = 0x80 / (rand_mod(random, 6) + 6);
        let mut scale = Q12(0x1810).mul(rand_mod(random, 0xb00) + 0x800);
        let (mut color, mut toward_red) = (IVec2::new(0x80, 0), true);
        let (mut positions, mut scales, mut colors) = (Vec::new(), Vec::new(), Vec::new());
        for draw in 0..24 {
            if age + draw >= end {
                break;
            }
            positions.push(position);
            scales.push(scale);
            colors.push(shares(&color));
            position += velocity;
            velocity.x -= velocity.x >> 6;
            velocity.z -= velocity.z >> 6;
            scale += growth;
            velocity.y += gravity;
            gravity -= gravity >> 4;
            trade(&mut color, step, &mut toward_red);
        }
        pool.hold(age, positions.len());
        puffs.push(Puff {
            positions,
            scales,
            tint: Tint::Track(colors),
            first: 0,
            space: Space::Summon,
        });
    }
    puffs
}

/// Returns the native velocity of a point from its nearest force source.
///
/// The nearest source by Manhattan distance gives its vector divided by
/// `divisor`. The source that was nearest before the last closer find adds
/// half its vector; it stays source 0 until the scan finds two closer ones.
fn force(point: &IVec3, divisor: i32) -> IVec3 {
    let (mut best, mut best_distance) = (0, i32::MAX);
    let (mut previous, mut previous_distance) = (0, i32::MAX);
    for (index, source) in data::FORCES.iter().enumerate() {
        let distance = (point.x - i32::from(source[0])).abs()
            + (point.y - i32::from(source[1])).abs()
            + (point.z - i32::from(source[2])).abs();
        if distance < best_distance {
            if best_distance < previous_distance {
                previous_distance = best_distance;
                previous = best;
            }
            best_distance = distance;
            best = index;
        }
    }
    let vector = |index: usize, lane: usize| {
        data::FORCES
            .get(index)
            .and_then(|source| source.get(lane))
            .map_or(0, |value| i32::from(*value))
    };
    // Integer division truncates toward zero; the half vector uses an arithmetic shift first.
    let lane = |lane: usize| vector(best, lane) / divisor + (vector(previous, lane) >> 1) / divisor;
    IVec3::new(lane(4), lane(5), lane(6))
}

/// Births a frame of force smoke whose puffs first draw at `age` and stop before `end`.
///
/// `frame` is the emitter frame. A puff's state starts at 0 to 7; state 0
/// never draws. The sprite group is the state's low four bits; the puff
/// draws until its state passes its end and reaches a group 15 boundary.
pub(super) fn forced(
    pool: &mut Pool,
    frame: i32,
    age: u32,
    end: u32,
    random: &mut SmallRng,
) -> Vec<Puff> {
    let count = (80 - frame) / 6 + rand_mod(random, 6);
    let mut puffs = Vec::new();
    for _ in 0..count {
        if !pool.free(age) {
            break;
        }
        let mut state = rand15(random) & 7;
        let mut last = state + 16 + rand_mod(random, 14);
        let mut position = IVec3::new(
            centered(random, 8000),
            rand_mod(random, 2100) - 940,
            -(rand_mod(random, 1500) + 400),
        );
        let step = 0x80 / (rand_mod(random, 6) + 6);
        let mut divisor = rand_mod(random, 40) + 22;
        let mut scale = Q12(0x1810).mul(rand_mod(random, 0xe00) + 0x800);
        if state == 0 {
            continue;
        }
        let first = (state & 15) as usize;
        let (mut color, mut toward_red) = (IVec2::new(0x80, 0), true);
        let (mut positions, mut scales, mut colors) = (Vec::new(), Vec::new(), Vec::new());
        let mut draw = 0;
        loop {
            if age + draw >= end {
                break;
            }
            let velocity = force(&position, divisor);
            colors.push(shares(&color));
            state += 1;
            let retired = last <= state && state & 15 == 15;
            if last <= state && !retired {
                last += 15 - (state & 15);
            }
            if divisor > 5 {
                divisor -= 1;
            }
            scale += scale >> 5;
            trade(&mut color, step, &mut toward_red);
            // The record moves and grows before it draws.
            position += velocity;
            positions.push(position);
            scales.push(scale);
            draw += 1;
            if retired {
                break;
            }
        }
        pool.hold(age, positions.len());
        puffs.push(Puff {
            positions,
            scales,
            tint: Tint::Track(colors),
            first,
            space: Space::Summon,
        });
    }
    puffs
}
