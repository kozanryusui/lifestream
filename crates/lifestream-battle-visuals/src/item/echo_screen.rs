//! Defines Echo Screen, the smoke cloud that spreads over each recipient.
//!
//! [`EchoScreen`] starts every recipient branch on the first tick.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x134` at the recipient. |
//! | 0..=14 | Spawns seven smoke sprites at the recipient; each plays the twelve `KEMURI` groups without moving. |
//! | 15 | Reveals the recipient's result. |
//! | 26 | Ends the branch after the last sprites finish; the root returns after the last branch ends. |
//!
//! # Sprite placement
//!
//! A sprite starts at the recipient's first attachment, moved toward the
//! camera by the actor's extent. Its camera-plane X and Y offsets are
//! `trunc(f * spread / 0x1000)` native units, with the spread
//! `extent * 0x1800 >> 12` and a factor `f` for each axis from a random angle
//! `a = random & 0x7ff`: `sin(a) - 0x1000` below `0x400`, otherwise
//! `0x1000 - sin(a)`. View Y points down, so the Bevy offset negates Y.
//! The Q12 scale is `0x2000 + (random & 0xfff)`.

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, PointSelection, SoundRecipe, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares the Echo Screen sprite bank and its start entry.
pub(crate) static ECHO_SCREEN: EffectScript = EffectScript {
    name: "echo-screen",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/item/yamabiko/kemuri.s",
        SpriteTextures::Single("ff7/data/battle/echoes.tex"),
        SpriteFrames::Range {
            start: 0,
            end: SPRITE_TICKS,
        },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&EchoScreen),
};

/// Spawns the smoke over each recipient and reveals its result at branch age 15.
#[derive(Clone, Copy)]
struct EchoScreen;

/// Defines the number of `KEMURI` groups; each sprite draws one group per battle frame.
const SPRITE_TICKS: usize = 12;

/// Defines the number of spawning ticks of a branch.
const SPAWN_TICKS: u32 = 15;

/// Defines the smoke sprites spawned on each spawn tick.
const SPRITES_PER_TICK: usize = 7;

/// Defines the branch age at which a branch ends after its last sprites finish.
const BRANCH_TICKS: u32 = SPAWN_TICKS - 1 + SPRITE_TICKS as u32;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

impl EffectBehavior for EchoScreen {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // Native spread `extent * 0x1800 >> 12` from the extent in Bevy units at 0.01.
            let extent = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map_or(0, |point| (point.extent / BATTLE_SCALE).round() as i32);
            let spread = Q12(extent).mul(0x1800);
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x134,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if age < SPAWN_TICKS {
                for _ in 0..SPRITES_PER_TICK {
                    let x = Q12(factor(context.random.random_range(0..0x800))).mul(spread);
                    let y = Q12(factor(context.random.random_range(0..0x800))).mul(spread);
                    let scale = Q12(context.random.random_range(0x2000..0x3000)).to_f32();
                    operations.push(EffectOperation::Sprite(SpriteRecipe {
                        // The recipient anchor keeps the actor's negative extent as its camera-ray offset.
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                        // View X/Y in native units convert at 0.01; view Y points down.
                        offset: Vec2::new(x as f32, -y as f32) * BATTLE_SCALE,
                        scale: SpriteScale::uniform(scale),
                        ..SpriteRecipe::DEFAULT
                    }));
                }
            }
            if age == SPAWN_TICKS {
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

/// Returns the signed Q12 offset factor of the random angle `angle` in `0..0x800`.
fn factor(angle: i32) -> i32 {
    if angle < 0x400 {
        Trig::F32Trunc.sin(Angle(angle)).0 - 0x1000
    } else {
        Trig::F32Trunc.sin(Angle(angle)).complement().0
    }
}
