//! Defines Break.
//!
//! [`Break`] runs a branch per result recipient; every branch starts together.
//! A branch draws a turning `WIND_1` whirl on the ground below the recipient,
//! a `BREAK_1` stone that fades in, holds and fades out, and a widening
//! `WIND_2` gust. Every mesh scales with the size factor
//! `F = (extent * 16 * base_scale) >> 12` halved, in native units. The base
//! scale includes placement and Small scaling, so Mini recipients draw at half size.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the whirl for 25 frames. |
//! | 15 | Starts the additive stone, which fades in over five frames. |
//! | 20 | Replaces the stone with its opaque material for 15 frames; starts the gust for 20 frames; reveals the recipient's result. |
//! | 35 | Replaces the stone with its additive material, which fades out over ten frames. |
//! | 45 | Ends the branch after the stone draws its last frame on age 44. |
//!
//! Sound `0x55` plays at the recipients on the first tick.
//!
//! # Packed color
//!
//! The second wind sets a black [packed color](crate#packed-color) before it
//! draws, so the controls of the whirl and the stone mix them toward black.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::ops::Range;

/// Declares the whirl, the two stone materials, the gust and the dispatch entry.
pub(crate) static BREAK: EffectScript = EffectScript {
    name: "break",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 500 precedes world-unit conversion.
            scale: 500.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                WHIRL.0,
                "ff7/data/battle/magic/break/wind_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            // Descriptor flags 0x00b4 draw the mesh opaque.
            ..MeshSource::new(
                SOLID_STONE.0,
                "ff7/data/battle/break_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            ..MeshSource::new(
                GLOWING_STONE.0,
                "ff7/data/battle/break_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                GUST.0,
                "ff7/data/battle/magic/break/wind_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Break),
};

/// Plays the whirl, the stone and the gust at each recipient and reveals its result at branch age 20.
///
/// Action bindings must supply result recipients with attachments.
#[derive(Clone, Copy)]
struct Break;

/// Defines the whirl mesh.
const WHIRL: MeshAssetId = MeshAssetId(0);

/// Defines the opaque stone mesh.
const SOLID_STONE: MeshAssetId = MeshAssetId(1);

/// Defines the additive stone mesh.
const GLOWING_STONE: MeshAssetId = MeshAssetId(2);

/// Defines the gust mesh.
const GUST: MeshAssetId = MeshAssetId(3);

/// Starts every recipient branch together.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved ground point below the recipient.
const POINT: usize = 0;

/// Defines the branch age that starts the stone.
const STONE_AGE: u32 = 15;

/// Defines the branch age that starts the gust and reveals the result.
const GUST_AGE: u32 = 20;

/// Defines the stone display duration in battle frames: it draws stone ages 0..=29.
const STONE_TICKS: i32 = 30;

/// Converts a Q12 scale to a dimensionless factor after the native size factor and the `0x7fff` cap.
fn sized(scale: i32, factor: i32) -> f32 {
    Q12(Q12(scale).mul(factor).min(0x7fff)).to_f32()
}

/// Builds a mesh clip at the saved ground point from per-age samples.
fn clip(mesh: MeshAssetId, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the whirl for size factor `factor`.
///
/// The X/Z scale is `0x100 + age * 0x350 / 25` and the Y scale `age * 0x380 / 25`.
/// The control holds `0x80` through age 14, then falls as `0x80 - (age - 15) * 0x80 / 10`.
/// The whirls of all recipients share a yaw that falls by `0xc0` per draw, so it
/// turns `recipients` times per frame.
fn whirl(factor: i32, recipients: i32) -> EffectOperation {
    let samples = (0..25)
        .map(|age| {
            let flat = sized(0x100 + age * 0x350 / 25, factor);
            let control = if age < 15 {
                0x80
            } else {
                0x80 - (age - 15) * 0x80 / 10
            };
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, -0xc0 * age * recipients, 0)),
                    scale: Vec3::new(flat, sized(age * 0x380 / 25, factor), flat),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    clip(WHIRL, samples)
}

/// Builds the stone material shown over stone ages `ages` for size factor `factor`.
///
/// The uniform scale is Q12 `0x300`. The additive material fades in with inverse
/// control `0x1000 - age * 0x1000 / 5` over ages 0..=4 and fades out with
/// `(age - 20) * 0x1000 / 10` over ages 20..=29; the opaque material shows ages 5..=19.
fn stone(mesh: MeshAssetId, ages: Range<i32>, factor: i32) -> EffectOperation {
    let scale = sized(0x300, factor);
    let samples = ages
        .map(|age| {
            let word = match age {
                0..5 => 0x1000 - Q12::ratio(age, 5).0,
                5..20 => 0,
                _ => Q12::ratio(age - 20, 10).0,
            };
            MeshSample {
                display_mix: color::keep(color::inverse_level(word)),
                ..MeshSample::scaled(scale)
            }
        })
        .collect();
    clip(mesh, samples)
}

/// Builds the gust for size factor `factor`.
///
/// The X/Z scale is `0x400 + age * 0x1100 / 20` with the size factor; the Y
/// scale stays Q12 `0x1000`. The inverse control is `age * 0x1000 / 20`.
fn gust(factor: i32) -> EffectOperation {
    let samples = (0..20)
        .map(|age| {
            let flat = sized(0x400 + age * 0x1100 / 20, factor);
            MeshSample {
                transform: Transform::from_scale(Vec3::new(flat, 1.0, flat)),
                display_mix: color::keep(color::inverse_level(Q12::ratio(age, 20).0)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    clip(GUST, samples)
}

impl EffectBehavior for Break {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x55,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        // The recipient count is bounded by the branch limit, so it fits in i32.
        let recipients = context.recipients as i32;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let extent = context
                .recipient_points
                .get(recipient)
                .cloned()
                .flatten()
                .context("break requires the recipient's attachment")?
                .scaled_extent;
            // F = (extent * 16 * base_scale) >> 12, halved. The scaled extent
            // already carries the base scale and converts back from Bevy units
            // to native units.
            let factor = (extent / BATTLE_SCALE * 16.0).floor() as i32 / 2;
            let mut branch = context.branch(Some(recipient), 0);
            match age {
                0 => {
                    branch.start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(POINT),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                    })?;
                    branch.start(whirl(factor, recipients))?;
                }
                STONE_AGE => branch.start(stone(GLOWING_STONE, 0..5, factor))?,
                GUST_AGE => {
                    branch.start(stone(SOLID_STONE, 5..20, factor))?;
                    branch.start(gust(factor))?;
                    branch.start(EffectOperation::RevealRecipient)?;
                }
                35 => branch.start(stone(GLOWING_STONE, 20..STONE_TICKS, factor))?,
                _ => {}
            }
        }
        Ok(Flow::until(context.recipients_done(
            &SPACING,
            STONE_AGE + STONE_TICKS as u32,
        )?))
    }
}
