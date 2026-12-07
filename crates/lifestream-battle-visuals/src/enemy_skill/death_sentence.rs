//! Defines Death Sentence's `5DETHDAT` model at the recipient.
//!
//! [`DeathSentence`] shows the auxiliary model at the first recipient's
//! attachment 10, facing as the recipient faces. The model's actor stream owns
//! its animation and fade-in. The model's lifetime ends 15 frames after the
//! termination age, which stands for the package's cleanup fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 1 | Captures the recipient frame and shows the model. |
//! | 17 | Plays sound `0x1a4` at the model. |
//! | 32 | The model termination starts; it fades out on ages 33..=47. |
//! | 36 | Reveals every result. |
//! | 50 | Returns. |

use lifestream_battle::authoring::{
    asset::{EffectAsset, ModelSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, ModelAssetId,
        ModelRecipe, ModelSlot, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;

/// Declares the `5DETHDAT` package and the dispatch entry.
pub(crate) static DEATH_SENTENCE: EffectScript = EffectScript {
    name: "death-sentence",
    assets: &[EffectAsset::Model(ModelSource {
        asset: ModelAssetId(0),
        prefix: "ff7/data/battle/5dethdat",
    })],
    entries: &EffectScriptEntry::start(&DeathSentence),
};

/// Shows the model at the first recipient, then reveals every result.
#[derive(Clone, Copy)]
struct DeathSentence;

/// Defines the age that shows the model.
const SHOW_AGE: u32 = 1;

/// Defines the model lifetime in battle frames: termination on age 32 plus the
/// 15-frame cleanup fade gives `32 - 1 + 16 = 47`.
const MODEL_TICKS: u16 = 47;

/// Defines the frame slot at the recipient.
const FRAME: usize = 0;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 36;

/// Defines the return age, after the source's last processed age 49.
const RETURN_AGE: u32 = 50;

impl EffectBehavior for DeathSentence {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut branch = context.branch(Some(0), 0);
        match age {
            SHOW_AGE => {
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::recipient(PointSelection::Attachment(10)),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Facing,
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                branch.start(EffectOperation::Model(ModelRecipe {
                    asset: ModelAssetId(0),
                    slot: ModelSlot(0),
                    ticks: MODEL_TICKS,
                    anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                    vanish: 14,
                    ..ModelRecipe::DEFAULT
                }))?;
            }
            17 => branch.start(EffectOperation::sound(SoundRecipe::at(
                0x1a4,
                EffectAnchor::frame(FRAME, Vec3::ZERO),
            )))?,
            REVEAL_AGE => context.reveal_recipients()?,
            _ => {}
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
