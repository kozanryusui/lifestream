//! Defines Greased Lightning's lightning flashes at each recipient.
//!
//! [`GreasedLightning`] runs a branch for each result recipient. Branch `n`
//! starts `4 * n` battle frames after the effect. The actor stream owns
//! Yuffie's dash to the recipient and her return; the effect draws no trail or
//! camera motion.
//!
//! # Timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient's attachment point. |
//! | 22 | Births a `JINRAI` flash at the captured point; plays sound `0x155` at the acting actor. |
//! | 30 | Plays sound `0x30` at the acting actor. |
//! | 55 | Births the second flash, plays sound `0x155` and reveals the recipient's result. |
//! | 70 | Ends the branch; the effect returns after the last branch ends. |
//!
//! # Flash
//!
//! The flash plays the five `JINRAI` groups once, one group per battle frame,
//! at Q12 scale `0x3000` without a camera-ray offset. Its request color is raw
//! grey `128`, which the sprite path draws as full white.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, PointSelection, SoundRecipe, SpriteRecipe,
        SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;

const FLASH_SOUND: u16 = 0x30;

/// Declares the flash bank and the dispatch entry.
pub(crate) static GREASED_LIGHTNING: EffectScript = EffectScript {
    name: "greased-lightning",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/jinrai.s",
        SpriteTextures::Single("ff7/data/battle/jinrai.tex"),
        SpriteFrames::Range { start: 0, end: 5 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&GreasedLightning),
};

/// Flashes each recipient twice and reveals its result with the second flash.
#[derive(Clone, Copy)]
struct GreasedLightning;

/// Starts each recipient branch four battle frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the branch age of the first flash.
const FIRST_FLASH_AGE: u32 = 22;

/// Defines the branch age of the second sound.
const SOUND_AGE: u32 = 30;

/// Defines the branch age of the second flash and the result.
const RESULT_AGE: u32 = 55;

/// Defines the branch lifetime in battle frames.
const BRANCH_TICKS: u32 = 70;

/// Defines the flash: Q12 scale `0x3000` is 3.0, and the request adds no camera-ray offset.
const FLASH: SpriteRecipe = SpriteRecipe {
    anchor: EffectAnchor::saved(0).unshifted(),
    scale: SpriteScale::uniform(3.0),
    ..SpriteRecipe::DEFAULT
};

impl EffectBehavior for GreasedLightning {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let actor = EffectAnchor::source(PointSelection::Attachment(0));
        for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            match branch_age {
                0 => branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?,
                FIRST_FLASH_AGE | RESULT_AGE => {
                    branch.start(EffectOperation::Sprite(FLASH))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x155,
                        actor.clone(),
                    )))?;
                    if branch_age == RESULT_AGE {
                        branch.start(EffectOperation::RevealRecipient)?;
                    }
                }
                SOUND_AGE => branch.start(EffectOperation::sound(SoundRecipe::at(
                    FLASH_SOUND,
                    actor.clone(),
                )))?,
                _ => {}
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
