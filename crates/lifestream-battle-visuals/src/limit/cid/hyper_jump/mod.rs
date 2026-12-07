//! Defines Hyper Jump's dive streak, landing rings, light rays, dome and its breakup.
//!
//! [`HyperJump`] runs a single timeline for the whole recipient group. The actor
//! stream owns the jump and the dive. At age 60 the timeline captures the
//! ground below the acting actor's first attachment point; every landing
//! visual uses that point.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 28 | Plays sound `0x30` at the acting actor. |
//! | 54..=59 | Draws the `FORCE` streak at the acting actor along its movement and plays sound `0xd4`. |
//! | 60 | Captures the landing point; starts the `WA` ring, the `HJ_HIT` flash, eight `KOU` rays and the morphing `DOMU1`, `DOMU3` and `HIKARI` dome; plays sound `0x98`. |
//! | 60, 62, 64 | Starts a `WA1` ring at native heights -600, -400 and -800. |
//! | 60..=79 | Births three `H_JUMP` sparks per frame. |
//! | 80 | Breaks the dome into 176 faces that turn about X and bounce at their start height, reveals every result and plays sounds `0x98` and `0xfa`. |
//! | 100 | Ends the effect. |
//!
//! The `DOMU1` and `DOMU3` dome meshes morph between their base and raised
//! vertex tables ([`data`]). The streak turns along the movement of the
//! acting actor's eighth attachment point. The breakup uses `DOMU5`, which
//! matches the 98-vertex geometry that the original embeds.

use crate::native::{acceleration, velocity_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::spin_rate;
use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ContinuityKey, EffectAnchor, EffectOperation, FragmentFloor, FragmentLaunch,
        FragmentRecipe, FragmentSnapshot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Q12};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

const BREAKUP_SOUND: u16 = 0xfa;
const LANDING_SOUND: u16 = 0x98;

/// Declares the streak, ray, ring and dome meshes, the spark and flash banks and the dispatch entry.
pub(crate) static HYPER_JUMP: EffectScript = EffectScript {
    name: "hyper_jump",
    assets: &[
        // Native descriptor multipliers precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            geometry_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                0,
                "ff7/data/battle/limit3/h_jump/force.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                1,
                "ff7/data/battle/kou.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/limit3/h_jump/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/limit3/h_jump/wa.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                4,
                "ff7/data/battle/wa1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            morph: Some(MeshMorph::Cycle(&DOMU_TABLES)),
            ..MeshSource::new(
                5,
                "ff7/data/battle/limit3/h_jump/domu1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            morph: Some(MeshMorph::Cycle(&DOMU_TABLES)),
            ..MeshSource::new(
                6,
                "ff7/data/battle/limit3/h_jump/domu3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // The breakup multiplies the descriptor multiplier 25 by its Q12 scale 0x3000, which is 3.
            scale: 75.0,
            texture_directory: Some("ff7/data/battle/limit3/h_jump"),
            ..MeshSource::new(
                7,
                "ff7/data/battle/domu5.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit3/h_jump/h_jump.s",
            SpriteTextures::Single("ff7/data/battle/hyper00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/limit3/h_jump/hj_hit.s",
            SpriteTextures::Single("ff7/data/battle/hyper01.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&HYPER_JUMP_START),
};

/// Supplies the state cloned at each Hyper Jump invocation.
static HYPER_JUMP_START: HyperJump = HyperJump { previous: None };

/// Plays the dive and landing visuals and reveals every result.
#[derive(Clone)]
struct HyperJump {
    /// Acting actor's eighth attachment position on the previous frame, in Bevy world units.
    previous: Option<Vec3>,
}

/// Defines the age that plays the jump sound.
const JUMP_AGE: u32 = 28;

/// Defines the age that starts the streak.
const STREAK_AGE: u32 = 54;

/// Defines the streak duration in battle frames.
const STREAK_TICKS: u32 = 6;

/// Defines the age that captures the landing point and starts the landing visuals.
const LANDING_AGE: u32 = 60;

/// Defines the number of spark birth frames.
const SPARK_TICKS: u32 = 20;

/// Defines the dome duration in battle frames.
const DOME_TICKS: u32 = 20;

/// Defines the age that breaks up the dome and reveals every result.
const BREAKUP_AGE: u32 = LANDING_AGE + DOME_TICKS;

/// Defines the age that ends the effect.
const END_AGE: u32 = 100;

/// Identifies the captured landing point.
const LANDING: usize = 0;

/// Lists the native Y offsets of the three `WA1` rings, started two frames apart.
const RING_HEIGHTS: [f32; 3] = [-600.0, -400.0, -800.0];

mod data;

/// Lists the base and raised vertex tables of `DOMU1` and `DOMU3`; shape weight one shows the raised table.
static DOMU_TABLES: [&[[i16; 3]]; 2] = [&data::DOMU1_SHAPES[0], &data::DOMU1_SHAPES[1]];

/// Returns the landing point without a camera-ray offset.
fn landing() -> EffectAnchor {
    EffectAnchor::saved(LANDING).unshifted()
}

/// Returns a twenty-frame ring at native height `height` above the landing point.
///
/// The ring's Q12 scale is age * 1200 and its black mix is age * 200.
fn ring(mesh: usize, height: f32) -> EffectOperation {
    let samples: Vec<_> = (0..20u32)
        .map(|age| MeshSample {
            // Native Y offsets point down; Bevy Y points up.
            transform: Transform {
                translation: Vec3::new(0.0, -height * BATTLE_SCALE, 0.0),
                scale: Vec3::splat(Q12((age * 1200) as i32).to_f32()),
                ..Transform::IDENTITY
            },
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age * 200) as i32).to_f32()),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: landing(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the forty-frame `KOU` ray `index` of eight.
///
/// Rays 0..=3 start at native pitch `0x200`, rays 4..=7 at `0x300`. The pitch
/// sways by `(sin(age * 0x200) * 64) >> 12` with sign -1 for the first group and
/// +1 for the second. The yaw starts at `index * 0x400` and rises by 1000 per
/// frame. Native pitch then yaw converts to Bevy `Ry(-yaw) * Rx(pitch)`.
fn ray(index: u32) -> EffectOperation {
    let (pitch, sign) = if index < 4 { (0x200, -1) } else { (0x300, 1) };
    let samples: Vec<_> = (0..40u32)
        .map(|age| {
            let sway =
                Q12::from_f32_trunc(((age << 9) as f32 * Angle::RADIANS_PER_UNIT).sin()).mul(64);
            let pitch = Angle(pitch + sway * sign).radians();
            let yaw = ((index << 10) + age * 1000) as f32 * Angle::RADIANS_PER_UNIT;
            // The Y scale starts at 0x100 and rises by 120 per frame on ages 0..=19.
            // The X and Z scales stay at 6000 and 0x6000.
            let height = 0x100 + 120 * age.min(20);
            MeshSample {
                transform: Transform {
                    rotation: Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(pitch),
                    scale: Vec3::new(6000.0, height as f32, 0x6000 as f32) / 4096.0,
                    ..Transform::IDENTITY
                },
                // The black mix is zero through age 19, then (age - 20) * 200.
                display_mix: Vec4::new(
                    0.0,
                    0.0,
                    0.0,
                    Q12((age.saturating_sub(20) * 200) as i32).to_f32(),
                ),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(1),
        anchor: landing(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the twenty-frame dome mesh `mesh`.
///
/// The dome's Q12 scale is `0x2000 + age * 200`. When `morph` is set, each draw
/// shows the shape phase of the following frame, `(age + 1) / 20`.
fn dome(mesh: usize, morph: bool) -> EffectOperation {
    let samples: Vec<_> = (0..DOME_TICKS)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                Q12((0x2000 + age * 200) as i32).to_f32(),
            )),
            shape: if morph {
                (age + 1) as f32 / DOME_TICKS as f32
            } else {
                0.0
            },
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: landing(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for HyperJump {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // The streak follows the movement of the acting actor's eighth attachment point.
        let position = context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(7).cloned().flatten());
        let movement = position
            .zip(self.previous)
            .map(|(position, previous)| position - previous);
        self.previous = position;
        let source = EffectAnchor::source(PointSelection::Attachment(0));
        if age == JUMP_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x30,
                    source.clone(),
                )))?;
        }
        if (STREAK_AGE..STREAK_AGE + STREAK_TICKS).contains(&age) {
            // The native streak turns its local +Y, Bevy local -Y, onto the movement.
            // Without movement it points down.
            let direction = movement
                .and_then(|movement| movement.try_normalize())
                .unwrap_or(Vec3::NEG_Y);
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(0),
                anchor: EffectAnchor::source(PointSelection::Attachment(7)),
                animation: MeshAnimation::Samples(Arc::from([MeshSample {
                    // Native Q12 scale 0x2000 is 2.0.
                    transform: Transform {
                        rotation: Quat::from_rotation_arc(Vec3::NEG_Y, direction),
                        scale: Vec3::splat(2.0),
                        ..Transform::IDENTITY
                    },
                    ..MeshSample::IDENTITY
                }])),
                // The streak continues its draw of the previous tick as Cid moves.
                continuity: Some(ContinuityKey(0)),
                ..MeshRecipe::DEFAULT
            }))?;
            if age == STREAK_AGE {
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    0xd4,
                    source.clone(),
                )))?;
            }
        }
        if age == LANDING_AGE {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(LANDING),
                anchor: source.clone().ground(),
            })?;
            effect.start(ring(3, 0.0))?;
            effect.start(EffectOperation::Sprite(SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                anchor: landing(),
                // Native Q12 scale 0x2000 is 2.0.
                scale: SpriteScale::uniform(2.0),
                ..SpriteRecipe::DEFAULT
            }))?;
            for index in 0..8 {
                effect.start(ray(index))?;
            }
            for (mesh, morph) in [(5, true), (6, true), (2, false)] {
                effect.start(dome(mesh, morph))?;
            }
            effect.start(EffectOperation::sound(SoundRecipe::at(
                LANDING_SOUND,
                source.clone(),
            )))?;
        }
        if let Some(height) = age
            .checked_sub(LANDING_AGE)
            .filter(|offset| offset % 2 == 0)
            .and_then(|offset| RING_HEIGHTS.get((offset / 2) as usize))
        {
            context.branch(None, 0).start(ring(4, *height))?;
        }
        if (LANDING_AGE..LANDING_AGE + SPARK_TICKS).contains(&age) {
            for spark in 0..3 {
                let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                let rise = context.random.random_range(0..100) as f32;
                // Native velocity per frame is (300 sin, -(random % 100), 300 cos).
                let velocity =
                    velocity_vec(Vec3::new(300.0 * angle.sin(), -rise, 300.0 * angle.cos()));
                context
                    .branch(None, spark)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            anchor: landing(),
                            // Native Q12 scale 0x2000 is 2.0.
                            scale: SpriteScale::uniform(2.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: Vec3::ZERO },
                            velocity: VectorSpread::Fixed { value: velocity },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if age == BREAKUP_AGE {
            let mut breakup = FragmentRecipe::new(7, 20);
            breakup.snapshot = FragmentSnapshot::Geometry {
                anchor: landing(),
                offset: Vec3::ZERO,
                shape: 0.0,
            };
            // Each face moves by a native planar speed of up to 199 and rises by
            // 100..=199 per frame, scaled by the breakup's Q12 scale 3. Native gravity
            // +20 per frame squared scales to 60.
            breakup.motion.launch = FragmentLaunch::Centroid {
                rate: Vec3::ZERO,
                shape: None,
                min: Vec3::new(-199.0, 100.0, -199.0) * 3.0 * BATTLE_SCALE * BATTLE_RATE,
                max: Vec3::new(199.0, 199.0, 199.0) * 3.0 * BATTLE_SCALE * BATTLE_RATE,
            };
            breakup.motion.acceleration = acceleration(IVec3::new(0, 60, 0));
            // A positive native Y offset clamps to zero and negates the Y velocity.
            breakup.motion.floor = Some(FragmentFloor::Bounce {
                height: 0.0,
                restitution: 1.0,
            });
            // Every face turns about its centroid by native 0x100 per frame around X.
            let spin = spin_rate(IVec3::new(0x100, 0, 0));
            breakup.motion.spin_min = spin;
            breakup.motion.spin_max = spin;
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::Fragments(breakup))?;
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x98,
                source.clone(),
            )))?;
            effect.start(EffectOperation::sound(SoundRecipe::at(
                BREAKUP_SOUND,
                source,
            )))?;
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= END_AGE))
    }
}
