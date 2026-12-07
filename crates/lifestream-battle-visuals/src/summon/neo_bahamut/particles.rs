//! Builds Neo Bahamut's electrical sprites, smoke, rocks, charging balls and breath rings.
//!
//! | Main ages | Element | Placement |
//! | --- | --- | --- |
//! | 5..=49 | Electrical sprites | Receiver rim at rest, moved toward the camera. |
//! | 25..=28 | Four smoke sprites per tick | Receiver rim at rest. |
//! | 25..=144 | Early rocks | Below the rising receiver, falling until they pass the ground plane. |
//! | 388..=409 | Three charging balls per tick | Around the attack origin, closing in over 20 ticks. |
//! | 430..=433 | Two `SONIC_1` rings per tick | Along the breath axis. |
//! | 445..=484 | Inward rocks | On the ground, flying toward the attack origin. |
//!
//! Positions use frame 0; native `(x, y, z)` converts to Bevy `(x, -y, -z)`
//! at 0.01. The rim samples interpolate between consecutive vertices of the 24
//! receiver vertices from vertex 49, which bound the captured ground, and do
//! not follow the receiver's lift. Each element draws on its birth tick with
//! age zero.

use super::{data, ROCK, ROCK_FADED};
use crate::native::world;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::recipe::{
    AnchorRadial, EffectAnchor, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
    ParticleDistribution, ParticleIntegrator, ParticleRecipe, SpriteAssetId, SpriteChoice,
    SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
};
use lifestream_battle::authoring::rotation::euler_yxz;

use crate::summon::bahamut::ease;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Identifies the electrical sprites over `VAHA2_1`.
pub(super) const ELECTRICAL: SpriteAssetId = SpriteAssetId(0);
/// Identifies the electrical sprites over `VAHA2_N`.
pub(super) const ELECTRICAL_GLOW: SpriteAssetId = SpriteAssetId(1);
/// Identifies the charging ball sprite.
pub(super) const BALL: SpriteAssetId = SpriteAssetId(2);
/// Identifies the smoke sprites.
pub(super) const SMOKE: SpriteAssetId = SpriteAssetId(3);
/// Identifies the breath ring.
pub(super) const SONIC_1: MeshAssetId = MeshAssetId(12);

/// Defines the main age of the electrical emitter.
const ELECTRICAL_AGE: u32 = 5;
/// Defines the main age of the smoke and early rock emitters.
const RECEIVER_AGE: u32 = 25;
/// Defines the main age of the charging ball emitter.
const BALL_AGE: u32 = 388;
/// Defines the main age of the breath, which starts the rings.
const BREATH_AGE: u32 = 430;
/// Defines the main age of the inward rock emitter.
pub(super) const INWARD_AGE: u32 = 445;

/// Samples a native point on the receiver rim.
///
/// An edge `k` in `0..24` and a Q12 weight `w` give
/// `(v[k] * w + v[(k + 1) % 24] * (0x1000 - w)) >> 12` over the rim vertices `v`.
fn rim(random: &mut SmallRng) -> Result<IVec3> {
    let edge = random.random_range(0..24_usize);
    let weight = random.random_range(0..0x1000);
    let vertex = |index: usize| -> Result<IVec3> {
        let [x, y, z] = data::RECEIVER_POSITIONS
            .get(49 + index)
            .context("receiver rim vertex is absent")?;
        Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
    };
    let (a, b) = (vertex(edge)?, vertex((edge + 1) % 24)?);
    Ok(Q12(weight).lerp_ivec3(b, a))
}

/// Returns the birth count of the electrical emitter at emitter age `e`.
///
/// The Q8 rate is `0x80 + ((e * 0x1000 / 20) << 7 >> 12)` over ages 0..=19 and
/// `0x100` from 20; the emitter starts `(((rate * e) & 0xff) + rate) >> 8` births.
fn electrical_births(emitter: i32) -> i32 {
    let rate = if emitter < 20 {
        Q12::ratio(emitter, 20).mul(0x80) + 0x80
    } else {
        0x100
    };
    (((rate * emitter) & 0xff) + rate) >> 8
}

/// Returns the electrical sprites born at a main age over 5..=49.
///
/// Each birth draws `ELEC_1` twice, over `VAHA2_1` and over `VAHA2_N`, at a
/// rim point moved 1000 native units toward the camera, at Q12 scale
/// `0x3000..0x4000`. It shows its eight groups in order and stops after
/// emitter age 44, so a birth at emitter age `e` lasts `min(8, 45 - e)` ticks.
pub(super) fn electrical(age: u32, random: &mut SmallRng) -> Result<Vec<SpriteRecipe>> {
    let Some(emitter) = age
        .checked_sub(ELECTRICAL_AGE)
        .filter(|emitter| *emitter < 45)
    else {
        return Ok(Vec::new());
    };
    let emitter = emitter as i32;
    let mut sprites = Vec::new();
    for _ in 0..electrical_births(emitter) {
        let point = rim(random)?;
        let scale = random.random_range(0..0x1000) + 0x3000;
        let ticks = (45 - emitter).min(8) as u16;
        for asset in [ELECTRICAL, ELECTRICAL_GLOW] {
            sprites.push(SpriteRecipe {
                assets: SpriteChoice::Fixed(asset),
                playback: SpritePlayback::Cycle { ticks },
                // Native 1000 units toward the camera convert to -10 Bevy units.
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed { distance: -10.0 },
                    ..EffectAnchor::frame(0, world(point))
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            });
        }
    }
    Ok(sprites)
}

/// Returns the smoke sprites born at a main age over 25..=28.
///
/// Four sprites per tick sit at rim points with Q12 scale `0x5000..0x8000`
/// and show the eight `SMOKE` groups in order. The request selects palette
/// row 8 of `SEFFECT1` directly.
pub(super) fn smoke(age: u32, random: &mut SmallRng) -> Result<Vec<SpriteRecipe>> {
    if !(RECEIVER_AGE..RECEIVER_AGE + 4).contains(&age) {
        return Ok(Vec::new());
    }
    (0..4)
        .map(|_| {
            let point = rim(random)?;
            let scale = random.random_range(0..0x3000) + 0x5000;
            Ok(SpriteRecipe {
                assets: SpriteChoice::Fixed(SMOKE),
                palettes: SpriteChoice::Fixed(8),
                anchor: EffectAnchor::frame(0, world(point)),
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            })
        })
        .collect()
}

/// Returns the early rocks born at a main age over 25..=144.
///
/// Emitter ages 0..=24 start five rocks at base height `-111 * e`, ages
/// 25..=44 start none and ages 45..=119 start one at `-200 * (e - 45)` with an
/// extra fade `0x200`. A rock takes a random variant, angle `A` and Q12
/// fraction `F`: it starts at `(4000 * sin(A) * F, base + 4000 * (1 - F),
/// 4000 * cos(A) * F)` with velocity `(m * sin(F), 0, m * cos(F))`, `m` in
/// `0..100`, Q12 scale `0x100..0x200` and rotation bytes from a random word.
///
/// The rock draws with its rotation bytes as Q12 angles. After each draw it
/// moves by its X and Y velocity; while Y stays below 1 it also moves by its Z
/// velocity, adds 50 to its Y velocity and turns its bytes by `(8, 32, 48)`,
/// otherwise it ends. Ages 0..=19 draw the opaque rock, mixed toward black by
/// the extra fade; ages 20..=24 draw the additive rock, mixed toward black by
/// `0x1000 - (0x1000 - f) * (0x1000 - extra) >> 12` with `f = (age - 20) / 5`.
pub(super) fn early_rocks(age: u32, random: &mut SmallRng) -> Vec<MeshRecipe> {
    let Some(emitter) = age
        .checked_sub(RECEIVER_AGE)
        .filter(|emitter| *emitter < 120)
        .map(|emitter| emitter as i32)
    else {
        return Vec::new();
    };
    let (count, base, extra) = match emitter {
        0..25 => (5, emitter * -111, 0),
        25..45 => return Vec::new(),
        _ => (1, (emitter - 45) * -200, 0x200),
    };
    (0..count)
        .flat_map(|_| {
            let variant = random.random_range(0..3_usize);
            let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(random.random_range(0..0x1000)));
            let fraction = random.random_range(0..0x1000);
            let ring = IVec2::new(sin.mul(4000), cos.mul(4000));
            let mut position = IVec3::new(
                Q12(fraction).mul(ring.x),
                base + Q12(fraction).complement().mul(4000),
                Q12(fraction).mul(ring.y),
            );
            let speed = random.random_range(0..100);
            let (spin_sin, spin_cos) = Trig::F32Trunc.sin_cos(Angle(fraction));
            let mut velocity = IVec3::new(spin_sin.mul(speed), 0, spin_cos.mul(speed));
            let scale = random.random_range(0..0x100) + 0x100;
            // A 15-bit random word leaves the third rotation byte zero.
            let word: u32 = random.random_range(0..0x8000);
            let mut bytes = [word as u8, (word >> 8) as u8, 0_u8];
            let mut samples = Vec::new();
            for age in 0..25 {
                let fade = if age < 20 {
                    extra
                } else {
                    let own = Q12::ratio(age - 20, 5).0;
                    0x1000 - Q12(own).complement().mul(0x1000 - extra)
                };
                samples.push(MeshSample {
                    transform: Transform {
                        translation: world(position),
                        rotation: euler_yxz(IVec3::from_array(bytes.map(i32::from))),
                        scale: Vec3::splat(Q12(scale).to_f32()),
                    },
                    display_mix: color::keep(color::inverse_level(fade)),
                    ..MeshSample::IDENTITY
                });
                position.x += velocity.x;
                position.y += velocity.y;
                if position.y >= 1 {
                    break;
                }
                position.z += velocity.z;
                velocity.y += 50;
                bytes = [
                    bytes[0].wrapping_add(8),
                    bytes[1].wrapping_add(32),
                    bytes[2].wrapping_add(48),
                ];
            }
            rock_clips(variant, samples)
        })
        .collect()
}

/// Splits a rock's samples into the opaque clip over ages 0..=19 and the additive clip from age 20.
fn rock_clips(variant: usize, mut samples: Vec<MeshSample>) -> Vec<MeshRecipe> {
    let faded = samples.split_off(samples.len().min(20));
    [(ROCK, samples), (ROCK_FADED, faded)]
        .into_iter()
        .filter(|(_, samples)| !samples.is_empty())
        .map(|(first, samples)| MeshRecipe {
            mesh: MeshAssetId(first + variant),
            anchor: super::FRAME,
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
        .collect()
}

/// Returns the charging balls born at a main age over 388..=409.
///
/// Three balls per tick start at the attack origin plus the native offset
/// `R * (r, 0, 0)`, where `R` turns by native Euler angles
/// `(rand & 0xfff, -0x400, rand % 0x300)` and `r` is `3000..5000`. Each moves
/// by the offset divided by -20 per tick, truncated per axis, so it reaches
/// the origin after 20 ticks. The ball shows the `TAMA1` group at Q12 scale
/// `0x300..0x600`, rises from black to full color over ten ticks and holds ten.
/// `heading` turns frame-local X and Z into world X and Z.
pub(super) fn balls(
    age: u32,
    attack: IVec3,
    heading: f32,
    random: &mut SmallRng,
) -> Vec<ParticleRecipe> {
    if !(BALL_AGE..BALL_AGE + 22).contains(&age) {
        return Vec::new();
    }
    (0..3)
        .map(|_| {
            let pitch = random.random_range(0..0x1000);
            let roll = random.random_range(0..0x300);
            let radius = random.random_range(0..2000) + 3000;
            // Native (r, 0, 0) converts to Bevy (r, 0, 0) at 0.01; the turned
            // Bevy offset converts back to native (x, -y, -z) * 100.
            let turned = euler_yxz(IVec3::new(pitch, -0x400, roll)) * Vec3::X * radius as f32;
            let offset = IVec3::new(turned.x as i32, -turned.y as i32, -turned.z as i32);
            let step = -offset / 20;
            let scale = random.random_range(0..0x300) + 0x300;
            let mirrored = |native: IVec3| {
                let frame = world(native);
                Vec3::new(frame.x * heading, frame.y, frame.z * heading)
            };
            let path: Vec<Vec3> = (0..20).map(|tick| mirrored(step * tick)).collect();
            ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(BALL),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 20,
                    },
                    color: SpriteColor::Fade {
                        from: Vec4::new(0.0, 0.0, 0.0, 1.0),
                        to: Vec4::ONE,
                        start: 0,
                        end: 10,
                    },
                    anchor: EffectAnchor::frame(0, world(attack + offset)),
                    scale: SpriteScale::uniform(Q12(scale).to_f32()),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed { value: Vec3::ZERO },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                integrator: ParticleIntegrator::Path(Arc::from(path)),
                ..ParticleRecipe::DEFAULT
            }
        })
        .collect()
}

/// Returns the breath rings born at a main age over 430..=433.
///
/// Breath age `b` sets `l = (b * 0x1000 >> 2) * 0x7b0c >> 12` and starts rings
/// at native breath-local Z `l - 500` and `l - 500 - 0xf61` with a random
/// native roll. The breath frame sits at the attack origin `attack` with
/// native pitch -21. Over ten ticks a ring's Q12 scale is
/// `0x400 + (s << 10 >> 12)` and its native fade is `s`, with
/// `s = ease(age / 10, 0x1ff)`; its roll grows by `0x80` per tick.
pub(super) fn rings(age: u32, attack: IVec3, random: &mut SmallRng) -> Vec<MeshRecipe> {
    let Some(breath) = age
        .checked_sub(BREATH_AGE)
        .filter(|breath| *breath < 4)
        .map(|breath| breath as i32)
    else {
        return Vec::new();
    };
    let length = Q12(0x7b0c).mul(breath << 10);
    let frame = euler_yxz(IVec3::new(-21, 0, 0));
    [length - 500, length - 500 - 0xf61]
        .into_iter()
        .map(|z| {
            let roll = random.random_range(0..0x1000);
            let samples = (0..10)
                .map(|ring_age: i32| {
                    let shape = Q12::from_f32_trunc(ease(ring_age as f32 / 10.0, 0x1ff)).0;
                    MeshSample {
                        transform: Transform {
                            // Native breath-local (0, 0, z) converts to Bevy (0, 0, -z) at 0.01.
                            translation: world(attack)
                                + frame * Vec3::new(0.0, 0.0, -(z as f32) * BATTLE_SCALE),
                            rotation: frame * euler_yxz(IVec3::new(0, 0, roll + ring_age * 0x80)),
                            scale: Vec3::splat(Q12(0x400 + Q12(0x400).mul(shape)).to_f32()),
                        },
                        opacity: 1.0 - Q12(shape.clamp(0, 0x1000)).to_f32(),
                        ..MeshSample::IDENTITY
                    }
                })
                .collect::<Vec<_>>();
            MeshRecipe {
                mesh: SONIC_1,
                anchor: super::FRAME,
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }
        })
        .collect()
}

/// Holds an inward rock's random birth values.
#[derive(Clone, Debug)]
pub(super) struct InwardBirth {
    /// Rock mesh variant in `0..3`.
    variant: usize,
    /// Native frame-local ground start; Y is zero.
    start: IVec3,
    /// Native speed per tick in `300..500`.
    speed: i32,
    /// Native X/Z pull magnitude per tick in `70..100`.
    pull: i32,
    /// Q12 scale in `0x20..0x120` that the birth writes into the shared scale.
    scale: i32,
}

impl InwardBirth {
    /// Supplies an unset birth, replaced at age 445.
    pub(super) const ZERO: Self = Self {
        variant: 0,
        start: IVec3::ZERO,
        speed: 0,
        pull: 0,
        scale: 0,
    };
}

/// Defines the number of inward rocks, one per tick.
pub(super) const INWARD_ROCKS: usize = 40;

/// Draws the random birth values of the 40 inward rocks in birth order.
pub(super) fn inward_births(random: &mut SmallRng) -> [InwardBirth; INWARD_ROCKS] {
    std::array::from_fn(|_| InwardBirth {
        variant: random.random_range(0..3_usize),
        start: IVec3::new(
            random.random_range(0..6000) - 3000,
            0,
            random.random_range(0..6000) - 3000,
        ),
        speed: random.random_range(0..200) + 300,
        pull: random.random_range(0..30) + 0x46,
        scale: random.random_range(0..0x100) + 0x20,
    })
}

/// Holds an inward rock's native motion state.
struct InwardRock {
    /// Rock mesh variant in `0..3`.
    variant: usize,
    /// Native frame-local position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Native X/Z acceleration per tick.
    acceleration: IVec2,
    /// Clip samples drawn so far.
    samples: Vec<MeshSample>,
}

/// Builds the inward rocks from their births, in birth order; rock `i` starts at main age `445 + i`.
///
/// A rock starts on the ground at native `(x, 0, z)` with `x` and `z` in
/// `-3000..3000`. Its direction `d` toward the attack origin `attack` halves
/// until each component lies within `±0x4000` and normalizes to Q12. It moves
/// at `d * (300..500) >> 12` per tick, and its X/Z velocity gains
/// `-d * (70..100) >> 12` per tick after the velocity damps by `0xf80 >> 12`.
///
/// Every rock shares one rotation and scale: each birth replaces the Q12
/// scale with `0x20..0x120`, and after each rock's draw the shared native
/// pitch grows by `s * 0x312 >> 12` and the roll by `s * 0x25 >> 12`, with
/// `s = ease(age / 30, -0x2e0)` of that rock's age. The shared angles start at
/// zero. A rock draws for 30 ticks; ages 20..=29 mix its color toward black by
/// `(age - 20) / 10`. Rocks draw in birth order within a tick.
pub(super) fn inward_rocks(attack: IVec3, births: &[InwardBirth]) -> Vec<MeshRecipe> {
    let mut rocks: Vec<InwardRock> = Vec::with_capacity(births.len());
    let mut angles = IVec3::ZERO;
    let mut scale = 0;
    for tick in 0..births.len() + 30 {
        if let Some(birth) = births.get(tick) {
            let mut direction = attack - birth.start;
            while direction.abs().max_element() > 0x4000 {
                direction >>= 1;
            }
            let length = direction.as_vec3().length();
            let unit = if length > 0.0 {
                (direction.as_vec3() * 4096.0 / length).as_ivec3()
            } else {
                IVec3::ZERO
            };
            scale = birth.scale;
            rocks.push(InwardRock {
                variant: birth.variant,
                position: birth.start,
                velocity: Q12Vec3(unit).scale(birth.speed),
                acceleration: IVec2::new(
                    Q12(-unit.x).mul(birth.pull),
                    Q12(-unit.z).mul(birth.pull),
                ),
                samples: Vec::with_capacity(30),
            });
        }
        for rock in rocks.iter_mut() {
            let age = rock.samples.len() as i32;
            if age >= 30 {
                continue;
            }
            let fade = if age < 20 {
                0
            } else {
                Q12::ratio(age - 20, 10).0
            };
            rock.samples.push(MeshSample {
                transform: Transform {
                    translation: world(rock.position),
                    rotation: euler_yxz(angles),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                display_mix: color::keep(color::inverse_level(fade)),
                ..MeshSample::IDENTITY
            });
            rock.position += rock.velocity;
            rock.velocity = IVec3::new(
                Q12(0xf80).mul(rock.velocity.x) + rock.acceleration.x,
                Q12(0xf80).mul(rock.velocity.y),
                Q12(0xf80).mul(rock.velocity.z) + rock.acceleration.y,
            );
            let shape = Q12::from_f32_trunc(ease(Q12::ratio(age, 30).to_f32(), -0x2e0)).0;
            angles.x += Q12(shape).mul(0x312);
            angles.z += Q12(shape).mul(0x25);
        }
    }
    rocks
        .into_iter()
        .map(|rock| MeshRecipe {
            mesh: MeshAssetId(ROCK + rock.variant),
            anchor: super::FRAME,
            animation: MeshAnimation::Samples(rock.samples.into()),
            ..MeshRecipe::DEFAULT
        })
        .collect()
}
