//! Defines Gauntlet's expanding light meshes and converging lines.
//!
//! [`Gauntlet`] runs a timeline for the whole invocation at the invocation
//! placement, which is the center of the result recipients. Two spinning meshes
//! grow there while white lines converge on the center. The arena turns dark
//! blue. The actor stream owns Yuffie's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 20 | Plays sounds `304` and `325` at the recipients' center. |
//! | 20..=70 | Births `trunc((80 - age) / 10)` lines on each frame, 156 in total. |
//! | 30 | Starts the 60-frame `ISSHOKU2` mesh and mixes the arena toward raw RGB `(0, 0, 64)` over ten frames. |
//! | 40 | Starts the 50-frame `ISSHOKU` mesh. |
//! | 80 | Reveals every result. |
//! | 100 | Returns the arena to its colors over ten frames and ends the effect. |
//!
//! # Meshes
//!
//! Both meshes use descriptor multiplier `25` and a black tint. A Q12
//! interpolation `i` sets the control byte to `255 - i / 16`, clamped at zero,
//! which scales the source color.
//!
//! | Mesh | Native yaw on frame `a` | Q12 scale on frame `a` | Interpolation on frame `a` |
//! | --- | --- | --- | --- |
//! | `ISSHOKU2` | `a * 32` | `0x800 + 200 * a` | `0x1000 - 256 * p`, `p = 2a` through age 8, `16` through age 44, then `16 - (a - 44)` |
//! | `ISSHOKU` | `a * 128` | `0x800 + 600 * min(a, 30)` | `0x1000 - 512 * p`, `p = a` through age 8, `8` through age 43, then `8 - (a - 43)` |
//!
//! `ISSHOKU` also rises by native `300` per frame from frame 31. A native yaw
//! of `0x1000` is a full turn. Native Y points down, so a positive native yaw
//! turns clockwise seen from above; Bevy uses a negative Y rotation.
//!
//! # Lines
//!
//! Each line has a random native yaw and draws for ten frames on the ground
//! below the center, native Y `0`. On its frame `a` the additive one-pixel
//! line runs from native distance `(10 - a) * 800`, colored black, to
//! `(10 - a) * 200`, colored raw grey `128`. Lines draw on their birth frame.

use super::{bloodfest::tint, clear_tranquil::converging_line};
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, LineRecipe, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, SoundPlacement, SoundRecipe, SoundVoice,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares both light meshes and the dispatch entry.
pub(crate) static GAUNTLET: EffectScript = EffectScript {
    name: "gauntlet",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                ISSHOKU,
                "ff7/data/battle/isshoku.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                ISSHOKU2,
                "ff7/data/battle/isshoku2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Gauntlet),
};

/// Grows both meshes, births the lines and reveals every result.
#[derive(Clone, Copy)]
struct Gauntlet;

/// Identifies the `ISSHOKU` mesh.
const ISSHOKU: usize = 0;

/// Identifies the `ISSHOKU2` mesh.
const ISSHOKU2: usize = 1;

/// Defines the age of the sounds and the first lines.
const SOUND_AGE: u32 = 20;

/// Defines the age after the last line frame.
const LINE_END: u32 = 80;

/// Defines the age that starts `ISSHOKU2` and the arena tint.
const OUTER_AGE: u32 = 30;

/// Defines the age that starts `ISSHOKU`.
const INNER_AGE: u32 = 40;

/// Defines the age that reveals every result.
const RESULT_AGE: u32 = 80;

/// Defines the age that ends the effect and starts the arena's return.
const RETURN_AGE: u32 = 100;

/// Defines the dark blue arena tint: raw RGB `(0, 0, 64)`.
const TINT: Vec3 = color::flat_rgb(IVec3::new(0, 0, 64));

/// Returns a mesh sample with a native yaw, Q12 scale, native height and Q12 interpolation.
fn sample(yaw: i32, scale: i32, height: i32, interpolation: i32) -> MeshSample {
    MeshSample {
        transform: Transform {
            // Native Y points down: native yaw turns the opposite way around Bevy Y.
            rotation: Quat::from_rotation_y(-Angle(yaw).radians()),
            // Native height -300 per frame converts to +3 world units in Bevy.
            translation: Vec3::new(0.0, -(height as f32) * BATTLE_SCALE, 0.0),
            scale: Vec3::splat(Q12(scale).to_f32()),
        },
        display_mix: color::keep(color::inverse_level(interpolation)),
        ..MeshSample::IDENTITY
    }
}

/// Returns the `ISSHOKU2` sample on frame `age`.
fn outer(age: i32) -> MeshSample {
    let phase = if age <= 8 {
        2 * age
    } else if age <= 44 {
        16
    } else {
        16 - (age - 44)
    };
    sample(age * 32, 0x800 + 200 * age, 0, 0x1000 - 256 * phase)
}

/// Returns the `ISSHOKU` sample on frame `age`.
fn inner(age: i32) -> MeshSample {
    let phase = if age <= 8 {
        age
    } else if age <= 43 {
        8
    } else {
        8 - (age - 43)
    };
    // The scale grows by 600 after each of the first 30 frames; the mesh rises 300 after each later frame.
    sample(
        age * 128,
        0x800 + 600 * age.min(30),
        -300 * (age - 30).max(0),
        0x1000 - 512 * phase,
    )
}

impl EffectBehavior for Gauntlet {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        match age {
            SOUND_AGE => {
                for sound in [304, 325] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe {
                            sound,
                            placement: SoundPlacement::Recipients,
                        },
                    })?;
                }
            }
            OUTER_AGE => {
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(
                            (0..RETURN_AGE - OUTER_AGE + 10)
                                .map(|age| tint(age, RETURN_AGE - OUTER_AGE))
                                .collect(),
                        ),
                        color: TINT,
                    },
                    target: ArenaTarget::Mix,
                })?;
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(ISSHOKU2),
                    animation: MeshAnimation::Samples((0..60).map(outer).collect()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            INNER_AGE => effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(ISSHOKU),
                animation: MeshAnimation::Samples((0..50).map(inner).collect()),
                ..MeshRecipe::DEFAULT
            }))?,
            _ => {}
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        if (SOUND_AGE..LINE_END).contains(&age) {
            // Earlier frames birth trunc((80 - m) / 10) lines each.
            let first: u32 = (SOUND_AGE..age).map(|m| (LINE_END - m) / 10).sum();
            let lines: Vec<_> = (0..(LINE_END - age) / 10)
                .map(|_| {
                    let yaw =
                        context.random.random_range(0..0x1000_u16) as f32 * Angle::RADIANS_PER_UNIT;
                    // The native local Z axis turned by yaw is (sin, 0, cos); Bevy negates Z.
                    // Lines draw raw grey 128 without doubling.
                    converging_line(
                        Vec3::new(yaw.sin(), 0.0, -yaw.cos()),
                        800.0,
                        Vec3::splat(color::flat(128)),
                    )
                })
                .collect();
            // Ages 71..=79 birth no lines.
            if !lines.is_empty() {
                context
                    .branch(None, first)
                    .start(EffectOperation::Lines(LineRecipe::new(
                        // The line center lies on the ground below the recipients' center.
                        EffectAnchor::INVOCATION.ground(),
                        lines.into(),
                    )))?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
