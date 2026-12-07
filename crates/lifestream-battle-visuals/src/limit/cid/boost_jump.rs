//! Defines Boost Jump's landing burst and hit flash.
//!
//! [`BoostJump`] runs a branch for each result recipient, four frames apart.
//! Each branch captures the recipient's first attachment point at branch age 0.
//! The actor stream owns the jump and the dive; the branch adds the sounds,
//! the burst at the landing and the hit flash.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient point. |
//! | 32 | Plays sound `0x30` at the acting actor. |
//! | 58 | Births sixteen `H_JUMP` sparks on the ground below the point, plays common impact `0x21` on the recipient and sound `0x15a`. |
//! | 68 | Plays the `HJ_HIT` flash at the point and sound `0x141`, and reveals the result. |
//! | 100 | Ends the branch. |

use crate::native::velocity_vec;
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorVisual, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares the spark and flash banks and the dispatch entry.
pub(crate) static BOOST_JUMP: EffectScript = EffectScript {
    name: "boost_jump",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit3/b_jump/h_jump.s",
            SpriteTextures::Single("ff7/data/battle/boost00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/limit3/b_jump/hj_hit.s",
            SpriteTextures::Single("ff7/data/battle/boost01.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&BoostJump),
};

/// Plays the landing burst and the hit flash at each recipient.
#[derive(Clone, Copy)]
struct BoostJump;

/// Starts each recipient branch four frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Identifies the captured recipient point.
const POINT: usize = 0;

/// Defines the branch age that plays the jump sound.
const JUMP_AGE: u32 = 32;

/// Defines the branch age that births the sparks.
const LANDING_AGE: u32 = 58;

/// Defines the branch age that plays the flash and reveals the result.
const HIT_AGE: u32 = 68;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 100;

/// Defines the number of sparks.
const SPARKS: u32 = 16;

/// Returns the captured point without a camera-ray offset.
fn point() -> EffectAnchor {
    EffectAnchor::saved(POINT).unshifted()
}

impl EffectBehavior for BoostJump {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            match age {
                0 => context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(POINT),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?,
                JUMP_AGE => context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0x30,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    )))?,
                LANDING_AGE => {
                    for spark in 0..SPARKS {
                        let angle = (spark << 8) as f32 * Angle::RADIANS_PER_UNIT;
                        let rise = context.random.random_range(0..200) as f32;
                        // Native velocity per frame is (200 sin, -(random % 200), 200 cos).
                        let velocity = velocity_vec(Vec3::new(
                            200.0 * angle.sin(),
                            -rise,
                            200.0 * angle.cos(),
                        ));
                        context.branch(Some(recipient), spark).start(
                            EffectOperation::ParticleBurst(ParticleRecipe {
                                sprite: SpriteRecipe {
                                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                                    anchor: point().ground(),
                                    // Native Q12 scale 0x2000 is 2.0.
                                    scale: SpriteScale::uniform(2.0),
                                    ..SpriteRecipe::DEFAULT
                                },
                                distribution: ParticleDistribution::Independent {
                                    position: VectorSpread::Fixed { value: Vec3::ZERO },
                                    velocity: VectorSpread::Fixed { value: velocity },
                                },
                                ..ParticleRecipe::DEFAULT
                            }),
                        )?;
                    }
                    let mut branch = context.branch(Some(recipient), 0);
                    branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                        0x21, 0x1000,
                    )))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x15a,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    )))?;
                }
                HIT_AGE => {
                    let mut branch = context.branch(Some(recipient), 0);
                    branch.start(EffectOperation::Sprite(SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        anchor: point(),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        ..SpriteRecipe::DEFAULT
                    }))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x141,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    )))?;
                    branch.start(EffectOperation::RevealRecipient)?;
                }
                _ => {}
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
