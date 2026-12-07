//! Builds Alexander's smoke puffs with their native per-frame paths.
//!
//! Every puff is a single-particle burst that follows the native positions of
//! its drawn battle frames. Puffs of the orbiting, descending and directed
//! emitters draw first on the battle frame after the emitter update that
//! births them; the radial puffs draw on their birth frame.
//!
//! | Emitter | Drawn frames | Path per battle frame |
//! | --- | --- | --- |
//! | Orbiting | 17, groups 0..=15 then 15 | Adds the rise to Y, then turns X and Z about Y; Z uses the new X |
//! | Descending | 16 | Adds native 130 to Y |
//! | Radial | 16 | Adds the velocity, then damps X/Z velocity by `0xf00 / 0x1000` |
//! | Directed | 10, groups `age * 16 / 10` | Adds the velocity, then damps it by `0xe00 / 0x1000` |
//!
//! # Coordinate space
//!
//! Paths use native effect-local XYZ and convert to frame-local Bevy
//! `(x, -y, -z) * 0.01`. Particle paths use world axes, so the frame's
//! heading sign multiplies the frame-local X and Z of every path point.

use super::{DIRECTED_SMOKE, ORBIT_SMOKE, SMOKE};
use crate::native::{word, world_float};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{vector, Angle, Trig, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, ParticleDistribution, ParticleIntegrator, ParticleRecipe, SpriteAssetId,
    SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
};
use lifestream_battle::authoring::rotation::euler_yxz;

use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Builds a puff that follows native positions, one per drawn battle frame.
///
/// `palette` is the palette row that the bank binds; `scale` is the native
/// Q12 sprite scale; `heading` is the frame's world Z sign. The sprite bank
/// must display as many frames as `path` holds.
fn puff(
    asset: usize,
    palette: u8,
    path: &[IVec3],
    scale: i32,
    color: Vec4,
    heading: f32,
) -> ParticleRecipe {
    let start = path.first().cloned().unwrap_or_default();
    let world = path
        .iter()
        .map(|point| {
            let point = world_float(*point);
            Vec3::new(point.x * heading, point.y, point.z * heading)
        })
        .collect::<Vec<_>>();
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            palettes: SpriteChoice::Fixed(palette),
            color: SpriteColor::Fixed { color },
            anchor: EffectAnchor::frame(0, world_float(start)),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(world.into()),
        ..ParticleRecipe::DEFAULT
    }
}

/// Builds `count` orbiting puffs of an emitter update.
///
/// A puff starts at native Y 0 on three sides of the arena: X 2000..=5999,
/// X -5999..=-2000, or Z 2000..=5999, each with the other axis in
/// -6000..=5999. It rises 20..=99 per frame and turns by `-(0..=63)` Q12 per
/// frame. Its Q12 scale is `0x1800..=0x4fff`.
pub(super) fn orbit(random: &mut SmallRng, count: u32, heading: f32) -> Vec<ParticleRecipe> {
    (0..count)
        .map(|_| {
            let (mut x, mut z) = match rand_mod(random, 3) {
                0 => (rand_mod(random, 4000) + 2000, centered(random, 12000)),
                1 => (-(rand_mod(random, 4000) + 2000), centered(random, 12000)),
                _ => (centered(random, 12000), rand_mod(random, 4000) + 2000),
            };
            let rise = -(rand_mod(random, 0x50) + 0x14);
            let step = -(rand15(random) & 0x3f);
            let scale = rand_mod(random, 0x3800) + 0x1800;
            let (sin, cos) = (TRIG.sin(Angle(step)), TRIG.cos(Angle(step)));
            let mut y = 0;
            let path: Vec<IVec3> = (0..17)
                .map(|_| {
                    let point = IVec3::new(x, y, z);
                    y += rise;
                    // The new X feeds the Z update, so the turn is not a pure rotation.
                    x = word(vector::rotate_xz(sin, cos, x, z).0);
                    z = word(vector::rotate_xz(sin, cos, x, z).1);
                    point
                })
                .collect();
            puff(ORBIT_SMOKE, 0, &path, scale, Vec4::ONE, heading)
        })
        .collect()
}

/// Builds the four descending puffs of an emitter update.
///
/// A puff starts on the native half ellipse `(cos * 3000, y, sin * 1500 - 500)`
/// with angle `0..=0x7ff` and Y -6000..=-1001. Its Q12 scale is `0x1000..=0x3fff`.
pub(super) fn descending(random: &mut SmallRng, heading: f32) -> Vec<ParticleRecipe> {
    (0..4)
        .map(|_| {
            let angle = rand15(random) & 0x7ff;
            let x = TRIG.cos(Angle(angle)).mul(3000);
            let y = rand_mod(random, 5000) - 6000;
            let z = TRIG.sin(Angle(angle)).mul(1500) - 500;
            let scale = rand_mod(random, 0x3000) + 0x1000;
            let path: Vec<IVec3> = (0..16)
                .map(|frame| IVec3::new(x, y + 130 * frame, z))
                .collect();
            puff(SMOKE, 0, &path, scale, Vec4::ONE, heading)
        })
        .collect()
}

/// Builds the 40 radial puffs: 20 around each native origin `(±4000, 0, 3000)`.
///
/// Sector `i` starts at angle `i * 0x1000 / 20 + 0..=0xcb` on a native radius
/// of 800. The puff moves outward at 50..=99 per frame and rises 30..=49 per
/// frame. Its Q12 scale is `0x2000..=0x3fff`.
pub(super) fn radial(random: &mut SmallRng, heading: f32) -> Vec<ParticleRecipe> {
    let mut puffs = Vec::new();
    for sector in 0..20 {
        for origin in [IVec3::new(4000, 0, 3000), IVec3::new(-4000, 0, 3000)] {
            let angle = Q12::ratio(sector, 20).0 + rand_mod(random, 0xcc);
            let (sin, cos) = (TRIG.sin(Angle(angle)), TRIG.cos(Angle(angle)));
            let mut point = origin + IVec3::new(sin.mul(800), 0, cos.mul(800));
            let speed = rand_mod(random, 50) + 50;
            let mut velocity =
                IVec3::new(sin.mul(speed), -(rand_mod(random, 20) + 30), cos.mul(speed));
            let scale = (rand15(random) & 0x1fff) + 0x2000;
            let path: Vec<IVec3> = (0..16)
                .map(|_| {
                    let drawn = point;
                    point += velocity;
                    velocity.x = Q12(velocity.x).mul(0xf00);
                    velocity.z = Q12(velocity.z).mul(0xf00);
                    drawn
                })
                .collect();
            puffs.push(puff(SMOKE, 0, &path, scale, Vec4::ONE, heading));
        }
    }
    puffs
}

/// Holds a directed-smoke channel's countdown, yaw and speed across emitter updates.
#[derive(Clone, Copy)]
pub(super) struct Steer {
    /// Emitter updates until the channel draws a new yaw and speed.
    countdown: i32,
    /// Native yaw of the channel; `0x1000` is a turn.
    yaw: i32,
    /// Native launch speed per battle frame.
    speed: i32,
}

impl Steer {
    /// Defines a channel that draws its yaw and speed on the next emitter update.
    pub(super) const IDLE: Self = Self {
        countdown: 0,
        yaw: 0,
        speed: 0,
    };
}

/// Defines the native origin of the directed smoke at Alexander's chest.
const CHEST: IVec3 = IVec3::new(0, -4200, 2500);

/// Builds the three directed puffs of an emitter update.
///
/// Each channel keeps its yaw `0x100..=0x6ff` and speed 100..=399 for 2..=4
/// updates, then draws new values. The puff turns native `(-300, 0, 0)` and
/// `(-speed, 0, 0)` by the native Euler angles `(0, yaw, -0x120)` for its
/// offset from [`CHEST`] and its velocity. Its Q12 scale is `0x1000..=0x17ff`.
/// The puffs use palette row 1 and the color bytes `(0x40, 0x40, 0x80)`,
/// doubled to `(128, 128, 255)`.
pub(super) fn directed(
    random: &mut SmallRng,
    steer: &mut [Steer; 3],
    heading: f32,
) -> Vec<ParticleRecipe> {
    steer
        .iter_mut()
        .map(|channel| {
            let current = channel.countdown;
            channel.countdown -= 1;
            if current == 0 {
                channel.yaw = rand_mod(random, 0x600) + 0x100;
                channel.countdown = rand_mod(random, 3) + 2;
                channel.speed = rand_mod(random, 300) + 100;
            }
            let turn = euler_yxz(IVec3::new(0, channel.yaw, -0x120));
            // Native vectors convert to Bevy axes for the turn and back afterwards.
            let native = |vector: Vec3| {
                let turned = turn * Vec3::new(vector.x, -vector.y, -vector.z);
                IVec3::new(
                    turned.x.round() as i32,
                    -turned.y.round() as i32,
                    -turned.z.round() as i32,
                )
            };
            let mut point = CHEST + native(Vec3::new(-300.0, 0.0, 0.0));
            let mut velocity = native(Vec3::new(-(channel.speed as f32), 0.0, 0.0));
            let scale = (rand15(random) & 0x7ff) + 0x1000;
            let path: Vec<IVec3> = (0..10)
                .map(|_| {
                    let drawn = point;
                    point += velocity;
                    velocity = Q12(0xe00).mul_ivec3(velocity);
                    drawn
                })
                .collect();
            puff(
                DIRECTED_SMOKE,
                1,
                &path,
                scale,
                Vec4::new(
                    color::modulation(0x40),
                    color::modulation(0x40),
                    color::modulation(0x80),
                    1.0,
                ),
                heading,
            )
        })
        .collect()
}
