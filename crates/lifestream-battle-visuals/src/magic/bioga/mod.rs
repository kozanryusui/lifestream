//! Defines Bioga, whose pulsing model, wobbling bubbles and rising smoke surround each recipient.
//!
//! [`Bioga`] runs a branch per result recipient; every branch starts on the
//! first tick. A branch saves the recipient's first attachment and the
//! recipient's Q12 size factor `F = (extent * 16 * base_scale) >> 12`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point; plays sound `0x5a` at the recipients on the first tick. |
//! | 0..=39 | Draws the `00` model at the point; it takes vertex frame `age & 15` before each draw. |
//! | 0, 2, 4, 6 | Starts bubble variant `age / 2` within native XYZ `[-1024, 1023]` of the point for 35 frames. |
//! | 0..=29 | Starts a `BIO_A` smoke sprite on the ground within native X/Z `[-1000, 999] * F >> 12` of the point; it rises `10..=149` native units per age for 20 frames. |
//! | 30 | Reveals the recipient's result. |
//! | 49 | Ends the branch after the last smoke draw on age 48. |
//!
//! # Sizes
//!
//! The model's uniform Q12 scale at age `a` is
//! `(((sin(a * 0x111) << 8) >> 13) + 0xe80) * e >> 12` times `F >> 12`,
//! capped at `0x7fff`, with the envelope `e = a * 0x1000 / 10` on ages
//! 0..=9, `0x1000` on ages 10..=29 and `0x1000 - (a - 30) * 0x1000 / 10` on
//! ages 30..=39.
//!
//! A bubble of variant `v` faces the camera with native X and Y scales
//! `0x1200 + (sin((a + 3 v) * f) << 9 >> 12)` for `f = 0x111` (X) and
//! `0x199` (Y). They grow by `a / 5` over ages 0..=4 and shrink by
//! `(10 - (a - 25)) / 10` over ages 25..=34, then take `* F >> 12`, capped at
//! `0x7fff`. The Z scale stays `0x1000`.
//!
//! The smoke's Q12 scale is `(0x1000..=0x19ff) * F >> 12`, capped at `0x7fff`.
//!
//! # Packed color
//!
//! The model control `128` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on it.
//!
//! # Differences
//!
//! - Bubbles and models of the same kind share their vertex buffers in the
//!   game, so a later draw sets the wobble of all of them. Lifestream deforms
//!   each on its own age (state left by other draws).

mod data;

use super::{
    bio::{smoke, SMOKE_GROUPS},
    bubble::bubble,
};
use crate::native::world;

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, AnchorSource, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection, SoundPlacement,
        SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the model, the smoke bank and the four bubbles.
///
/// The model uses descriptor flags `0xb1`, which select additive blending,
/// with native geometry multiplier 100.
pub(crate) static BIOGA: EffectScript = EffectScript {
    name: "bio3",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            morph: Some(MeshMorph::Cycle(&FRAMES)),
            ..MeshSource::new(
                MODEL,
                "ff7/data/battle/00.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/magic/bio3/bio_a.s",
            SpriteTextures::Single("ff7/data/battle/bioga102.tex"),
            SpriteFrames::Indices(&SMOKE_GROUPS),
            EffectBlend::Additive,
        )),
        bubble(BUBBLE, 0, "ff7/data/battle/bioga100.tex"),
        bubble(BUBBLE + 1, 1, "ff7/data/battle/bioga100.tex"),
        bubble(BUBBLE + 2, 2, "ff7/data/battle/bioga101.tex"),
        bubble(BUBBLE + 3, 3, "ff7/data/battle/bioga102.tex"),
    ],
    entries: &EffectScriptEntry::start(&Bioga),
};

/// Lists the model's vertex frames in shape-weight order.
static FRAMES: [&[[i16; 3]]; 16] = {
    let mut frames: [&[[i16; 3]]; 16] = [&[]; 16];
    let mut index = 0;
    while index < 16 {
        frames[index] = &data::BIOGA_FRAMES[index];
        index += 1;
    }
    frames
};

/// Identifies the `00` model.
const MODEL: usize = 0;

/// Identifies the first bubble mesh; variant `v` uses `BUBBLE + v`.
const BUBBLE: usize = 1;

/// Defines the `BIO_A` smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(0);

/// Plays the model, bubbles and smoke at each recipient and reveals its result at branch age 30.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Bioga;

/// Starts every recipient branch on the first tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved recipient point; bubble `v` places its path in slot `1 + v`.
const POINT: usize = 0;

/// Defines the number of model draws.
const MODEL_TICKS: i32 = 40;

/// Defines the number of bubble draws.
const BUBBLE_TICKS: i32 = 35;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 30;

/// Defines the branch age after the last smoke draw.
const END: u32 = 49;

/// Multiplies a Q12 scale by the size factor and caps it at `0x7fff`.
fn sized(value: i32, factor: i32) -> i32 {
    Q12(value).mul(factor).min(0x7fff)
}

/// Builds the model clip at the point over its 40 draws.
///
/// The shape weight is the age; the frame cycle takes frame `age & 15`.
fn model(factor: i32) -> EffectOperation {
    let samples = (0..MODEL_TICKS)
        .map(|age| {
            let envelope = match age {
                0..=9 => Q12::ratio(age, 10).0,
                10..=29 => 0x1000,
                _ => 0x1000 - Q12::ratio(age - 30, 10).0,
            };
            let size = Q12(((Trig::F32RoundMasked.sin(Angle(age * 0x111)).0 << 8) >> 13) + 0xe80)
                .mul(envelope);
            MeshSample {
                shape: age as f32,
                ..MeshSample::scaled(Q12(sized(size, factor)).to_f32())
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(MODEL),
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the camera-facing bubble of `variant` along the path in its slot.
fn bubble_clip(variant: i32, factor: i32) -> EffectOperation {
    let samples = (0..BUBBLE_TICKS)
        .map(|age| {
            let phase = age + variant * 3;
            let scale = |frequency: i32| {
                let wave = 0x1200
                    + Trig::F32RoundMasked
                        .sin(Angle(phase * frequency))
                        .mul(0x200);
                let wave = match age {
                    0..=4 => wave * age / 5,
                    5..=24 => wave,
                    _ => wave * (10 - (age - 25)) / 10,
                };
                Q12(sized(wave, factor)).to_f32()
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::new(scale(0x111), scale(0x199), 1.0)),
                shape: age as f32,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(BUBBLE + variant as usize),
        anchor: EffectAnchor {
            source: AnchorSource::Path(AnchorSlot(1 + variant as usize)),
            ground: false,
            radial: AnchorRadial::Fixed { distance: 0.0 },
        },
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Bioga {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x5a,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let extent = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .context("bioga requires each recipient's attachment")?
                .scaled_extent;
            // F = (extent * 16 * base_scale) >> 12. The scaled extent already
            // carries the base scale and converts back from Bevy units to native units.
            let factor = (extent / BATTLE_SCALE * 16.0).floor() as i32;
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(model(factor));
            }
            if age <= 6 && age % 2 == 0 {
                let variant = (age / 2) as i32;
                let random = &mut context.random;
                let offset = IVec3::new(
                    random.random_range(-0x400..0x400),
                    random.random_range(-0x400..0x400),
                    random.random_range(-0x400..0x400),
                );
                operations.push(EffectOperation::CapturePath {
                    slot: AnchorSlot(1 + variant as usize),
                    origin: EffectAnchor::saved(POINT),
                    offsets: Arc::from(vec![world(offset); BUBBLE_TICKS as usize]),
                });
                operations.push(bubble_clip(variant, factor));
            }
            if age <= 29 {
                operations.push(smoke(
                    context,
                    SMOKE,
                    POINT,
                    1000,
                    10..150,
                    0x1000..0x1a00,
                    factor,
                ));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, END)?))
    }
}
