//! Defines Mog Dance's dancing `MOGDAT` model and the recipient sparkles.
//!
//! [`MogDance`] shows `MOGDAT` native `900` units along Z from the
//! target-mask center, turned away from the source's facing. The model turns
//! half a turn while it dances. Each recipient then emits sparkle pairs at
//! random model points and reveals its result after the last pair.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the center. |
//! | 6 | Shows `MOGDAT` with native yaw `source yaw + 0x800`; its stream fades it in and loops motion 0. |
//! | 21, 29, 37, 44, 50 | Plays sound `0x263` at the model position. |
//! | 36 | Turns the model by `0x800`. |
//! | 48 | Plays sound 8 at the center; starts the recipient branches. |
//! | 50..=65 | The model fades out over 14 frames and ends. |
//!
//! # Recipient branch timeline
//!
//! Branches start together for up to four recipients, otherwise ten frames apart.
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=29 | Starts two `SEFFECT1` sparkles at random model points of the recipient, each for nine frames. |
//! | 29 | Reveals the recipient. |
//!
//! The model offset is native Z `+900` when the source's yaw is exactly
//! `0x800` and `-900` otherwise. Sparkles take one of the palette words
//! `0x7807`, `0x7847`, `0x7947`, `0x7887` and `0x78c7`; each word shifted right
//! by 6, less the texture palette origin 480, gives rows 0, 1, 5, 2 and 3.
//! Their texture row is `random % 3 * 32`.
//!
//! # Allowed differences
//!
//! - Randomness details (AGENTS.md category): the original advances a model
//!   point cursor by `1 + (random & 3)` for each sparkle. Lifestream selects a
//!   random model point.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, ModelSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ModelAssetId, ModelRecipe, ModelSlot, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Angle;
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Identifies the frame at the target-mask center in world axes.
const CENTER: usize = 0;

/// Declares the `MOGDAT` package and the `SEFFECT1` sparkle rows.
pub(crate) static MOG_DANCE: EffectScript = EffectScript {
    name: "mogdat",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/mogdat",
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            // Model point scatter can cross scene surfaces; the sparkles overlay them.
            depth: ModelDepth::Overlay,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(0),
                    frames: &nine_frames(0),
                },
                AtlasVariant {
                    asset: SpriteAssetId(1),
                    frames: &nine_frames(32),
                },
                AtlasVariant {
                    asset: SpriteAssetId(2),
                    frames: &nine_frames(64),
                },
            ],
            palettes: &PALETTES,
        }),
    ],
    entries: &EffectScriptEntry::start(&MogDance { yaw: 0 }),
};

/// Lists the sparkle palette rows.
const PALETTES: [u8; 5] = [0, 1, 5, 2, 3];

/// Lists the sparkle texture rows as sprite banks.
const BANKS: [SpriteAssetId; 3] = [SpriteAssetId(0), SpriteAssetId(1), SpriteAssetId(2)];

/// Plays the dancing model and the recipient sparkles.
///
/// Action bindings must supply the source's pose.
#[derive(Clone, Copy)]
struct MogDance {
    /// Invocation-owned native source yaw in `0..0x1000`, captured on age 0.
    yaw: i32,
}

/// Defines the age that shows the model.
const MODEL_AGE: u32 = 6;

/// Defines the model lifetime: event 2 at age 50, then a 14-frame fade and its cleanup frame.
const MODEL_TICKS: u16 = 60;

/// Defines the model age of the half turn, owner age 36.
const TURN_AGE: usize = 30;

/// Defines the age that starts the recipient branches.
const BRANCH_AGE: u32 = 48;

/// Defines the sparkle pairs of each recipient, one per frame.
const PAIRS: u32 = 30;

/// Defines the owner's last age.
const LAST_AGE: u32 = 50;

impl EffectBehavior for MogDance {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .context("mog dance requires the source pose")?;
            // Bevy yaw about Y is the negated native yaw.
            let (bevy_yaw, _, _) = source.rotation.to_euler(EulerRot::YXZ);
            self.yaw = (Angle::units_from_radians(-bevy_yaw).round() as i32) & 0xfff;
        }
        let yaw = self.yaw;
        // Native Z +900 or -900 converts to Bevy Z -9.0 or +9.0.
        let offset = Vec3::new(
            0.0,
            0.0,
            if yaw == 0x800 { -900.0 } else { 900.0 } * BATTLE_SCALE,
        );
        let mut effect = context.branch(None, 0);
        if age == 0 {
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CENTER),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if age == MODEL_AGE {
            let pose = |turn: i32| Transform {
                translation: offset,
                rotation: euler_yxz(IVec3::new(0, yaw + 0x800 + turn, 0)),
                scale: Vec3::ONE,
            };
            let poses: Vec<Transform> = (0..=TURN_AGE)
                .map(|model_age| pose(if model_age < TURN_AGE { 0 } else { 0x800 }))
                .collect();
            effect.start(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: MODEL_TICKS,
                anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
                vanish: 14,
                poses: Cow::Owned(poses),
                ..ModelRecipe::DEFAULT
            }))?;
        }
        if matches!(age, 21 | 29 | 37 | 44 | 50) {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x263,
                EffectAnchor::frame(CENTER, offset),
            )))?;
        }
        if age == BRANCH_AGE {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                8,
                EffectAnchor::INVOCATION,
            )))?;
        }
        // Up to four recipients start together; more start ten frames apart.
        let interval = if context.recipients > 4 { 10 } else { 0 };
        let mut done = age >= LAST_AGE;
        for recipient in 0..context.recipients {
            let start = BRANCH_AGE + interval * recipient as u32;
            if age < start + PAIRS - 1 {
                done = false;
            }
            let Some(local) = age.checked_sub(start) else {
                continue;
            };
            let mut branch = context.branch(Some(recipient), 0);
            if local < PAIRS {
                branch.start(EffectOperation::ParticleBurst(sparkles()))?;
            }
            if local == PAIRS - 1 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(done))
    }
}

/// Builds a sparkle pair at random model points of the branch recipient.
///
/// Each sparkle moves along the camera ray by native `-500` and jitters by
/// `random % 500 - 250` native units on each axis. The Q12 scale is
/// `(random & 0xfff) + 0x1000`.
fn sparkles() -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed { distance: -5.0 },
                ..EffectAnchor::recipient(PointSelection::Random)
            },
            assets: SpriteChoice::Random(&BANKS),
            palettes: SpriteChoice::Random(&PALETTES),
            scale: SpriteScale::q12_masked(0x1000, 0xfff),
            ..SpriteRecipe::DEFAULT
        },
        count: 2,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: Vec3::new(-2.5, -2.49, -2.49),
                max: Vec3::new(2.49, 2.5, 2.5),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Lists the nine atlas cells of a texture row: U `0, 32, .., 224, 0`.
const fn nine_frames(row: u16) -> [[u16; 2]; 9] {
    [
        [0, row],
        [32, row],
        [64, row],
        [96, row],
        [128, row],
        [160, row],
        [192, row],
        [224, row],
        [0, row],
    ]
}
