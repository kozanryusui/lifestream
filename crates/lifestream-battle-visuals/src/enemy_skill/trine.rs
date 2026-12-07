//! Defines Trine's two rotating triangle meshes over the recipients and the yellow arena tint.
//!
//! [`Trine`] draws `TRAINN_1` twice at the recipients' center, 896 native units
//! above the ground. Both meshes grow for 18 frames and turn in opposite
//! directions. The arena mixes toward raw RGB `(48, 48, 0)`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xa0` at the recipients' center; starts both meshes and the arena tint. |
//! | 0..=17 | The meshes grow by Q12 `524` and `218` per frame. |
//! | 44..=56 | The mesh intensity falls by 10 of 128 per frame. |
//! | 49 | Reveals every result. |
//! | 52..=59 | The arena tint falls back. |
//! | 61 | Returns after the meshes draw their last frame on age 60. |

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares the triangle mesh and the dispatch entry.
pub(crate) static TRINE: EffectScript = EffectScript {
    name: "trine",
    assets: &[EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 0x0019 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/trainn_1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })],
    entries: &EffectScriptEntry::start(&Trine),
};

/// Plays both meshes and the arena tint, then reveals every result.
#[derive(Clone, Copy)]
struct Trine;

/// Defines the mesh display duration in battle frames: the meshes draw ages 0..=60.
const MESH_TICKS: i32 = 61;

/// Defines the number of frames in which the meshes grow.
const GROWTH_TICKS: i32 = 18;

/// Defines the native height of the mesh center: Y `-896` converts to 8.96 world units up.
const HEIGHT: f32 = 896.0 * BATTLE_SCALE;

/// Defines the arena tint target: raw stage RGB `(48, 48, 0)`.
const TINT: Vec3 = Vec3::new(color::flat(48), color::flat(48), 0.0);

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 49;

/// Defines the return age.
const RETURN_AGE: u32 = 61;

/// Builds a mesh clip that grows by `growth` in Q12 per frame and turns by `spin` native units per frame.
///
/// Each age draws before its update. The raw intensity is 128 through age 43,
/// then `max(128 - (age - 44) * 10, 0)`; it mixes the mesh color toward black.
fn mesh(growth: i32, spin: IVec3) -> MeshRecipe {
    let samples = (0..MESH_TICKS)
        .map(|age| {
            let intensity = if age < 44 {
                128
            } else {
                (128 - (age - 44) * 10).max(0)
            };
            let scale = Q12(growth * age.min(GROWTH_TICKS)).to_f32();
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, HEIGHT, 0.0),
                    rotation: euler_xyz(spin * age),
                    scale: Vec3::splat(scale),
                },
                display_mix: color::keep(color::modulation(intensity)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(0),
        // The center uses the recipients' center on the ground.
        anchor: EffectAnchor::INVOCATION.ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the arena tint weight on `age`: Q12 `age * 384` before age 8, `3072`
/// through age 51, then falling by `384` per frame.
fn tint(age: i32) -> f32 {
    let fade = match age {
        0..8 => age * 384,
        8..52 => 3072,
        _ => (3072 - (age - 52) * 384).max(0),
    };
    color::stage_weight(fade)
}

impl EffectBehavior for Trine {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe {
                sound: 0xa0,
                placement: SoundPlacement::Recipients,
            }))?;
            effect.start(EffectOperation::Mesh(mesh(524, IVec3::new(-40, 8, -40))))?;
            effect.start(EffectOperation::Mesh(mesh(218, IVec3::new(40, -8, 40))))?;
            // The tint clears on age 60.
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..60).map(tint).collect()),
                    color: TINT,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
