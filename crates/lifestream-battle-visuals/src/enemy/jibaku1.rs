//! Defines JIBAKU1's explosion cloud around the acting enemy.
//!
//! Suicide, Self-destruct and Destroyed play this effect. [`Jibaku1`] runs a
//! branch for each result recipient, starting four ticks apart. Each branch
//! reveals its recipient at once and bursts explosions around the source.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source point and reveals the recipient's result. |
//! | 0..=9 | Spawns an explosion sprite near the saved source point each tick. |
//! | 20 | Ends the branch; the root returns after the last branch ends. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;

/// Declares JIBAKU1's explosion sprite bank and its dispatch entry.
pub(crate) static JIBAKU1: EffectScript = EffectScript {
    name: "jibaku1",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/zibaku1.s",
        SpriteTextures::Single("ff7/data/battle/zibaku1.tex"),
        SpriteFrames::Range { start: 0, end: 16 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Jibaku1),
};

/// Plays recipient-spaced explosion clouds and result reveals.
#[derive(Clone, Copy)]
struct Jibaku1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of explosion sprites of a branch, one per tick from age zero.
const EXPLOSIONS: u32 = 10;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 20;

impl EffectBehavior for Jibaku1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x7c,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The explosions use the actor's first selector, which is its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if age < EXPLOSIONS {
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(0).unshifted(),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-5.0, -4.99, -4.99),
                            max: Vec3::new(4.99, 5.0, 5.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
