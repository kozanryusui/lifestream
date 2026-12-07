//! Defines HAKAI's electric sparks over each recipient under a flickering blue screen overlay.
//!
//! Power Plus, Adrenaline, Destroyed, Change and the Hyper item play
//! [`HAKAI`](crate::enemy::hakai::HAKAI). [`Hakai`] runs a branch for each result recipient,
//! starting four ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=29 | Adds the blue screen overlay `(0, 0, 32)` on even ages and `(0, 0, 64)` on odd ages. |
//! | 0..=21 | Starts a spark each tick near a random model point of the recipient. |
//! | 29 | Reveals the recipient's result. |
//! | 30 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x186` at the acting actor on age 0.
//!
//! A spark draws `BIRIBIRI` or `B_FLIP`, chosen at random, at the model point
//! plus independent native offsets in `[-200, 199]`. Its Q12 scale is
//! `0x1800 + random(0x1000)`. It plays its twelve groups once.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares HAKAI's spark banks, its overlay quad and its dispatch entry.
pub(crate) static HAKAI: EffectScript = EffectScript {
    name: "hakai",
    assets: &[
        // The bundle loads both tables over `BIRIBIRI` from the battle root.
        EffectAsset::Sprite(SpriteSource::new(
            SPARKS[0],
            "ff7/data/battle/biribiri.s",
            SpriteTextures::Single(TEXTURE),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SPARKS[1],
            "ff7/data/battle/b_flip.s",
            SpriteTextures::Single(TEXTURE),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&Hakai),
};

/// Names the `BIRIBIRI` page.
const TEXTURE: &str = "ff7/data/battle/biribiri.tex";

/// Lists the bank identities of `BIRIBIRI` and `B_FLIP`.
const SPARKS: [usize; 2] = [0, 1];

/// Identifies the blue overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(2);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 30;

/// Defines the number of ticks that start sparks.
const SPARK_TICKS: u32 = 22;

/// Plays recipient-spaced sparks, blue overlays and result reveals.
#[derive(Clone, Copy)]
struct Hakai;

impl EffectBehavior for Hakai {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x186,
                    EffectAnchor::source(PointSelection::Placement),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::Mesh(overlay()));
            }
            if age < SPARK_TICKS {
                let bank = SPARKS[context.random.random_range(0..SPARKS.len())];
                let scale = Q12(0x1800 + context.random.random_range(0..0x1000)).to_f32();
                operations.push(spark(bank, scale));
            }
            if age == BRANCH_TICKS - 1 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Defines the blue overlay of a branch: `(0, 0, 32 + 32 * (age % 2)) / 255`, added to the screen.
fn overlay() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..BRANCH_TICKS)
        .map(|age| MeshSample {
            display_mix: Vec4::new(0.0, 0.0, color::flat(32 + 32 * (age % 2) as i32), 1.0),
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a spark of bank `bank` at Q12-derived scale `scale` near a random recipient model point.
fn spark(bank: usize, scale: f32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Random).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native offsets [-200, 199] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-2.0, -1.99, -1.99),
                max: Vec3::new(1.99, 2.0, 2.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
