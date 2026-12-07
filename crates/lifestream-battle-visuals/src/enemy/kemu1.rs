//! Defines KEMU1's smoke trail from the acting enemy to each recipient.
//!
//! Enemy Escape plays this effect on the escaping enemy itself, so its smoke
//! stays at the enemy. [`Kemu1`] runs a branch for each result recipient,
//! starting four ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points. |
//! | 0..=15 | Advances a sixteenth of the way to the recipient and spawns a smoke sprite there. |
//! | 15 | Reveals the recipient's result. |
//! | 25 | Ends the branch after the last smoke sprite finishes; the root returns after the last branch ends. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;

/// Declares KEMU1's smoke sprite bank and its dispatch entry.
pub(crate) static KEMU1: EffectScript = EffectScript {
    name: "kemu1",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/special/kemu1/kemu1.s",
        SpriteTextures::Single("ff7/data/battle/threat.tex"),
        SpriteFrames::Range { start: 0, end: 10 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Kemu1),
};

/// Plays recipient-spaced smoke trails and result reveals.
#[derive(Clone, Copy)]
struct Kemu1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of smoke steps between the source and the recipient.
const STEPS: u32 = 16;

/// Defines the branch age at which a recipient branch ends: the last spawn at
/// age 15 plays its ten frames through age 24.
const BRANCH_TICKS: u32 = 25;

impl EffectBehavior for Kemu1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x31,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The source uses the actor's attacker selector and the recipient its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(8)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if age < STEPS {
                // Each step first advances by (recipient - source) / 16, so the last smoke reaches the recipient.
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::between(0, 1, (age + 1) as f32 / STEPS as f32),
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: SpriteScale::uniform(2.0),
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
            if age == STEPS - 1 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
