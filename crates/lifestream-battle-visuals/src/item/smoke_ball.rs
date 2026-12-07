//! Defines Smoke Ball, the smoke that covers the party's escape.
//!
//! [`SmokeBall`] fills the upper screen with smoke while the party escapes. It
//! reveals every result recipient at age 0, because the smoke tracks no recipient.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x261` at the stereo center and reveals the results. |
//! | 0..=29 | Spawns seven smoke sprites at random screen points; each plays its twelve frames. |
//! | 30 | Returns; the last sprites finish at age 41. |
//!
//! Screen points span logical X `-160..=159` and Y `-120..=-29`, with Y downward.
//! The sprites follow the camera, so they keep their screen points.
//!
//! The original reads the current projection distance on every draw. Battle
//! actions play one at a time and Smoke Ball starts no focal track, so the
//! distance stays at the battle default `0x200` for the whole tree.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{EffectAnchor, EffectOperation, SoundRecipe, SpriteRecipe},
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;

const SMOKE_SOUND: u16 = 0x261;

/// Declares the Smoke Ball sprite bank and its two dispatch entries, which play the same timeline.
pub(crate) static SMOKE_BALL: EffectScript = EffectScript {
    name: "smoke-ball",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/item/kemuri/kemuri.s",
        SpriteTextures::Single("ff7/data/battle/smkball.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&SmokeBall { state: SEED }),
};

/// Spawns screen-locked smoke for thirty ticks.
#[derive(Clone, Copy)]
struct SmokeBall {
    /// Cosmetic xorshift state that places the smoke; gameplay randomness stays untouched.
    state: u32,
}

/// Defines the nonzero cosmetic seed of the smoke placement sequence.
const SEED: u32 = 0x2545_f491;

/// Defines the number of ticks that spawn smoke.
const SPAWN_TICKS: u32 = 30;

/// Defines the smoke sprites spawned on each spawn tick.
const SPRITES_PER_TICK: usize = 7;

/// Converts a logical screen pixel to a camera-local distance in Bevy world units.
///
/// The original draws at four times the screen point and four times the
/// current projection distance, so the point projects to the screen point
/// `(x, y)`. Native units convert at 0.01.
const PIXEL: f32 = 4.0 * BATTLE_SCALE;

/// Defines the camera-local depth of the smoke: `4 * 0x200` native units forward.
///
/// `0x200` is the battle projection distance, which no focal track changes
/// during this tree.
const DEPTH: f32 = 4.0 * 512.0 * BATTLE_SCALE;

impl SmokeBall {
    /// Returns the next value below `count` from the cosmetic sequence.
    fn below(&mut self, count: u32) -> u32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        self.state % count
    }
}

impl EffectBehavior for SmokeBall {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(SMOKE_SOUND)))?;
            context.reveal_recipients()?;
        }
        if context.age >= SPAWN_TICKS {
            return Ok(Flow::Return);
        }
        for _ in 0..SPRITES_PER_TICK {
            let x = self.below(320) as f32 - 160.0;
            let y = self.below(92) as f32 - 120.0;
            // Screen Y points down; camera-local Y points up.
            let point = Vec3::new(x * PIXEL, -y * PIXEL, -DEPTH);
            context
                .branch(None, 0)
                .start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::view(point),
                    ..SpriteRecipe::DEFAULT
                }))?;
        }
        Ok(Flow::Running)
    }
}
