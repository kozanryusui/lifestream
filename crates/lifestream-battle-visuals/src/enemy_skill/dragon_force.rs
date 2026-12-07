//! Defines Dragon Force's turning dragon poses and camera-facing light at the recipient.
//!
//! [`DragonForce`] plays the effect at the first recipient's first attachment
//! point. Eight `DRAGON_1..4` poses turn about the vertical axis by `-288`
//! native angle units per frame. The first four shrink from full size and fade
//! in from black; the last four grow from zero and fade out to black. The
//! `LIGHT` mesh faces the camera and rolls by `0x20` per frame.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x130` at the recipients' center; saves the recipient point; starts the light for 53 frames. |
//! | 1, 5, 9, 13 | Starts a shrinking pose for 13 frames, using `DRAGON_1..4` in order. |
//! | 18, 22, 26, 30 | Starts a growing pose for 13 frames, using `DRAGON_1..4` in order. |
//! | 55 | Reveals every result. |
//! | 61 | Returns after the pose emitter ends on age 60. |

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;

/// Declares the four dragon poses, the light mesh and the dispatch entry.
pub(crate) static DRAGON_FORCE: EffectScript = EffectScript {
    name: "dragon-force",
    assets: &[
        pose(0, "ff7/data/battle/dragon_1.rsd"),
        pose(1, "ff7/data/battle/dragon_2.rsd"),
        pose(2, "ff7/data/battle/dragon_3.rsd"),
        pose(3, "ff7/data/battle/dragon_4.rsd"),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 75 precedes world-unit conversion.
            scale: 75.0,
            // The light names `DRAGON.TIM`, which the archive root holds.
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/blue/dragonn/light.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DragonForce),
};

/// Declares a dragon pose mesh with native descriptor multiplier 25.
const fn pose(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Plays the dragon poses and the light at the first recipient, then reveals every result.
#[derive(Clone, Copy)]
struct DragonForce;

/// Defines the light mesh.
const LIGHT: MeshAssetId = MeshAssetId(4);

/// Defines the recipient branch that owns the saved point.
const RECIPIENT: usize = 0;

/// Defines the slot of the recipient's first attachment point.
const CENTER: usize = 0;

/// Lists the ages that start a pose; the first four shrink and the last four grow.
const POSE_AGES: [u32; 8] = [1, 5, 9, 13, 18, 22, 26, 30];

/// Defines the pose display duration in battle frames: poses draw ages 0..=12.
const POSE_TICKS: i32 = 13;

/// Defines the light display duration in battle frames: the light draws ages 0..=52.
const LIGHT_TICKS: i32 = 53;

/// Defines the pose yaw step in native angle units per frame.
const YAW_STEP: i32 = -288;

/// Defines the pose scale step in Q12: `0x1000 / 12`.
const SCALE_STEP: i32 = 0x1000 / 12;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 55;

/// Defines the return age.
const RETURN_AGE: u32 = 61;

/// Builds pose `index` in `0..8`; indices below four shrink and the others grow.
///
/// Each age draws before its update. The Q12 black mix of a shrinking pose is
/// `0x1000 - age * 0x200` before age 8, then zero; a growing pose starts at yaw
/// `0x200` and mixes `min((age - 4) * 0x200, 0x1000)` after age 3.
fn pose_clip(index: usize) -> EffectOperation {
    let shrinking = index < 4;
    let samples = (0..POSE_TICKS)
        .map(|age| {
            let (yaw, scale, mix) = if shrinking {
                let mix = if age < 8 { 0x1000 - age * 0x200 } else { 0 };
                (0, (0x1000 - SCALE_STEP * age).max(0), mix)
            } else {
                let mix = if age > 3 {
                    ((age - 4) * 0x200).min(0x1000)
                } else {
                    0
                };
                (0x200, SCALE_STEP * age, mix)
            };
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, yaw + YAW_STEP * age, 0)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32()),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(index % 4),
        anchor: EffectAnchor::saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the camera-facing light.
///
/// The Q12 scale grows by `0x1333 / 12 = 409` after draws 0..=11, is set to
/// `0x1333` after draws 12..=39 and falls by 409 afterward. The light sits
/// `scale >> 2` native units toward the camera.
fn light() -> EffectOperation {
    let target = 0x1333;
    let step = target / 12;
    let mut scale = 0;
    let mut samples = Vec::with_capacity(LIGHT_TICKS as usize);
    for age in 0..LIGHT_TICKS {
        samples.push(MeshSample {
            transform: Transform {
                translation: Vec3::ZERO,
                rotation: euler_yxz(IVec3::new(0, 0, 0x20 * age)),
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            radial: -((scale >> 2) as f32) * BATTLE_SCALE,
            ..MeshSample::IDENTITY
        });
        scale = match age {
            0..12 => scale + step,
            12..40 => target,
            _ => scale - step,
        };
    }
    EffectOperation::Mesh(MeshRecipe {
        mesh: LIGHT,
        anchor: EffectAnchor::saved(CENTER),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for DragonForce {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x130,
                    placement: SoundPlacement::Recipients,
                }))?;
            let mut branch = context.branch(Some(RECIPIENT), 0);
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            })?;
            branch.start(light())?;
        }
        if let Some(index) = POSE_AGES.iter().position(|start| *start == age) {
            context.branch(Some(RECIPIENT), 0).start(pose_clip(index))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
