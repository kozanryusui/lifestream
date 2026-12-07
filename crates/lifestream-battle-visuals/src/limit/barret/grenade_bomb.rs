//! Defines Grenade Bomb's shock ring, explosion dome, fragments and smoke.
//!
//! [`GrenadeBomb`] runs a single timeline for the whole recipient group. Every
//! visual starts at the midpoint of the recipients' X/Z bounds on the ground,
//! raised by 10 native units. The actor stream owns the throw motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 40 | Raises the white screen overlay in one frame, plays sound `0xfa` and starts the ten-frame `SHOUGEKI` shock ring. |
//! | 41 | Fades the overlay over three frames. |
//! | 43..=62 | Draws the turning `GLENADE`, `CBOMBER` and `NETSU` dome and the `IMPULSE` wave. |
//! | 43..=48 | Births seven `HAHEN` fragments per frame, tumbling in world axes. |
//! | 43..=57 | Births four `SMOG` puffs per frame on the dome's edge. |
//! | 65 | Reveals every result and ends the effect. |

use crate::native::world;
use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{num::NonZeroU8, sync::Arc};

/// Declares the explosion meshes, the fragment and smoke banks and the dispatch entry.
pub(crate) static GRENADE_BOMB: EffectScript = EffectScript {
    name: "grenade_bomb",
    assets: &[
        // Every native descriptor multiplier is 200 and precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/glenade.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/cbomber.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            // The descriptor shares its directory with another effect's file names.
            geometry_directory: Some("ff7/data/battle"),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                2,
                "ff7/data/battle/limit/glenade/impulse.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/shougeki.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                4,
                "ff7/data/battle/netsu.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit/glenade/hahen.s",
            SpriteTextures::Single("ff7/data/battle/grenad01.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/smog.s",
            SpriteTextures::Single("ff7/data/battle/grenad00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&GrenadeBomb),
};

/// Plays the explosion at the recipients' center and reveals every result.
#[derive(Clone, Copy)]
struct GrenadeBomb;

/// Defines the age that raises the overlay and starts the shock ring.
const FLASH_AGE: u32 = 40;

/// Defines the age that starts the dome, the wave, the fragments and the smoke.
const BLAST_AGE: u32 = 43;

/// Defines the dome and wave duration in battle frames, ages 0 through 19.
const BLAST_TICKS: u16 = 20;

/// Defines the number of fragment birth frames.
const FRAGMENT_TICKS: u32 = 6;

/// Defines the number of smoke birth frames.
const SMOKE_TICKS: u32 = 15;

/// Defines the number of smoke display frames, one for each `SMOG` group.
const SMOKE_DRAWS: u32 = 8;

/// Defines the age that reveals every result and ends the effect.
const REVEAL_AGE: u32 = 65;

/// Defines the overlay fade duration in battle frames.
const OVERLAY_FADE: NonZeroU8 = match NonZeroU8::new(3) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Defines the explosion center: the ground below the recipients, raised by native 10 units.
const CENTER: Vec3 = Vec3::new(0.0, 10.0 * BATTLE_SCALE, 0.0);

/// Identifies the frame at the explosion's ground center, in world axes.
const CENTER_FRAME: usize = 0;

/// Defines a fragment's display lifetime in battle frames.
const FRAGMENT_DRAWS: usize = 15;

/// Lists the fragment groups that fragments select at birth.
const FRAGMENT_GROUPS: [usize; 3] = [0, 1, 2];

/// Returns the dome's native Q12 scale at dome age `age`: `age * 512 / 20`, holding 486 after age 19.
fn dome_scale(age: u32) -> f32 {
    Q12((age.min(u32::from(BLAST_TICKS) - 1) * 512 / 20) as i32).to_f32()
}

impl EffectBehavior for GrenadeBomb {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // The original centers the explosion on the midpoint of the recipients'
            // X/Z bounds on the ground; the invocation position averages their
            // model roots, so the frame offset moves it to that midpoint.
            let placements: Vec<Vec3> = context
                .recipient_points
                .iter()
                .flatten()
                .map(|point| point.placement)
                .collect();
            let bound = |pick: fn(&Vec3) -> f32| {
                placements
                    .iter()
                    .map(pick)
                    .fold((f32::MAX, f32::MIN), |(low, high), value| {
                        (low.min(value), high.max(value))
                    })
            };
            let (left, right) = bound(|point| point.x);
            let (near, far) = bound(|point| point.z);
            let offset = if placements.is_empty() {
                Vec3::ZERO
            } else {
                Vec3::new(
                    (left + right) / 2.0 - context.origin.x,
                    0.0,
                    (near + far) / 2.0 - context.origin.z,
                )
            };
            context
                .branch(None, 0)
                .start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(CENTER_FRAME),
                    origin: EffectAnchor::INVOCATION.ground(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset,
                    reach: None,
                    floor: false,
                }))?;
        }
        let anchor = EffectAnchor::frame(CENTER_FRAME, Vec3::ZERO);
        if age == FLASH_AGE {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }))?;
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0xfa,
                anchor.clone(),
            )))?;
            // Native Q12 scale is age * 0x2000 / 10 and the black mix is age * 0x1000 / 10.
            let samples: Vec<_> = (0..10u32)
                .map(|age| MeshSample {
                    transform: Transform {
                        translation: CENTER,
                        scale: Vec3::splat(Q12(((age << 13) / 10) as i32).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12::ratio(age as i32, 10).to_f32()),
                    ..MeshSample::IDENTITY
                })
                .collect();
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(3),
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if age == FLASH_AGE + 1 {
            context
                .branch(None, 0)
                .start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: OVERLAY_FADE,
                }))?;
        }
        if age == BLAST_AGE {
            let mut effect = context.branch(None, 0);
            // The dome turns by -0x40 native units of yaw per frame, a Bevy turn in the
            // opposite direction. Its black mix is zero through age 9, then
            // (age - 10) * 0x1000 / 10.
            let dome = |factor: f32| -> Arc<[MeshSample]> {
                (0..u32::from(BLAST_TICKS))
                    .map(|age| MeshSample {
                        transform: Transform {
                            translation: CENTER,
                            rotation: Quat::from_rotation_y(
                                (0x40 * age) as f32 * Angle::RADIANS_PER_UNIT,
                            ),
                            scale: Vec3::splat(dome_scale(age) * factor),
                        },
                        display_mix: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            Q12::ratio(age.saturating_sub(10) as i32, 10).to_f32(),
                        ),
                        ..MeshSample::IDENTITY
                    })
                    .collect()
            };
            for (mesh, factor) in [
                (0, 1.0),
                (1, 1.0),
                // Native Q12 scale 0x4000 multiplies `NETSU` by four.
                (4, 4.0),
            ] {
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(mesh),
                    anchor: anchor.clone(),
                    animation: MeshAnimation::Samples(dome(factor)),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            // The wave scale is age * 1024 / 20; its black mix is 0x800 through age 9,
            // then 0x800 + (age - 10) * 0x800 / 10.
            let wave: Vec<_> = (0..u32::from(BLAST_TICKS))
                .map(|age| MeshSample {
                    transform: Transform {
                        translation: CENTER,
                        scale: Vec3::splat(Q12(((age << 10) / 20) as i32).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(
                        0.0,
                        0.0,
                        0.0,
                        Q12((0x800 + age.saturating_sub(10) * 0x800 / 10) as i32).to_f32(),
                    ),
                    ..MeshSample::IDENTITY
                })
                .collect();
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(2),
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(wave.into()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if (BLAST_AGE..BLAST_AGE + FRAGMENT_TICKS).contains(&age) {
            for _ in 0..7 {
                let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                let roll =
                    context.random.random_range(-0x300..0x300) as f32 * Angle::RADIANS_PER_UNIT;
                let speed = context.random.random_range(500..1000) as f32;
                // Native Ry(yaw) * Rz(roll) applied to (0, -speed, 0) gives
                // (sin(roll) * speed * cos(yaw), -cos(roll) * speed,
                // -sin(roll) * speed * sin(yaw)), truncated to native words.
                let mut velocity = IVec3::new(
                    (roll.sin() * speed * yaw.cos()) as i32,
                    (-roll.cos() * speed) as i32,
                    (-roll.sin() * speed * yaw.sin()) as i32,
                );
                // Each frame moves by the velocity, then damps it by 0xf00 / 0x1000
                // with truncation and adds native gravity 0x32 to Y.
                let mut position = IVec3::ZERO;
                let path: Arc<[Vec3]> = (0..FRAGMENT_DRAWS)
                    .map(|_| {
                        let point = CENTER + world(position);
                        position += velocity;
                        velocity = Q12(0xf00).mul_ivec3(velocity);
                        velocity.y += 0x32;
                        point
                    })
                    .collect();
                context
                    .branch(None, 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            playback: SpritePlayback::Hold {
                                frame: SpriteChoice::Random(&FRAGMENT_GROUPS),
                                ticks: 15,
                            },
                            // Native RGB 128 holds through age 9, then falls by 128 / 5 per frame to 26 at age 14.
                            color: SpriteColor::Fade {
                                from: Vec4::ONE,
                                to: Vec3::splat(color::modulation(26)).extend(1.0),
                                start: 10,
                                end: 14,
                            },
                            anchor: anchor.clone().unshifted(),
                            // Native Q12 scale 0x1000..=0x1fff is 1.0 through 2.0.
                            scale: SpriteScale::UniformRange { min: 1.0, max: 2.0 },
                            // The sheet tumbles in world axes from native Euler zero; each native
                            // angle byte grows by -128..=127 per frame, 16 angle units per step.
                            orientation: SpriteOrientation::Euler {
                                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                                angles: VectorSpread::Fixed { value: Vec3::ZERO },
                                rates: VectorSpread::BoxRange {
                                    min: sprite_euler(Vec3::new(-2048.0, 2032.0, 2032.0)),
                                    max: sprite_euler(Vec3::new(2032.0, -2048.0, -2048.0)),
                                },
                            },
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: CENTER },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        integrator: ParticleIntegrator::Path(path),
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if (BLAST_AGE..BLAST_AGE + SMOKE_TICKS).contains(&age) {
            for _ in 0..4 {
                let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                // Native direction (sin, 0, cos) converts to Bevy (sin, 0, -cos).
                let direction = Vec3::new(angle.sin(), 0.0, -angle.cos());
                // Each puff sits 18000 native units times the dome's current scale from the center.
                let path: Arc<[Vec3]> = (0..SMOKE_DRAWS)
                    .map(|draw| {
                        CENTER
                            + direction
                                * (18000.0 * BATTLE_SCALE * dome_scale(age - BLAST_AGE + draw))
                    })
                    .collect();
                let start = path.first().cloned().unwrap_or(CENTER);
                context
                    .branch(None, 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                            anchor: anchor.clone().unshifted(),
                            // Native Q12 scale 0x1000..=0x17ff is 1.0 through 1.5.
                            scale: SpriteScale::UniformRange { min: 1.0, max: 1.5 },
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: start },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        integrator: ParticleIntegrator::Path(path),
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}
