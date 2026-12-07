//! Defines Climhazzard's flash, rising sprite and sword ribbon.
//!
//! [`Climhazzard`] runs a single timeline for the whole recipient group. The
//! actor stream owns the jump and the strike motion; the effect samples the
//! acting actor's root while those motions run.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 36 | Raises the white screen overlay in one frame. |
//! | 37 | Plays the six-frame `HAZARD` sprite at native `(0, 0, -500)` in the actor's frame, fades the overlay over five frames and plays sound `0x12` there. |
//! | 56..=70 | Draws the sword ribbon between the actor's root and native `(0, 0, -1000)` in its frame. |
//! | 59 | Plays sound `0x1b` at the acting actor. |
//! | 79 | Reveals every result and ends the effect. |
//!
//! The original ribbon writes four interpolated edge pairs per frame. Each
//! segment draws ten times and fades its raw RGB `(255, 0, 128)` toward the
//! current tint, which is black for an ordinary scene. Lifestream draws a ribbon
//! with four sections per frame and a ten-frame history whose color falls from
//! that RGB at the head to black at the tail. The original also rescales each
//! edge pair to exactly `1000` native units along the sword axis; with an
//! unscaled actor root the pair already has that length, so Lifestream omits
//! the correction.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, OverlayRamp, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, TrailProfile, TrailRecipe,
        TrailSource,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::num::NonZeroU8;

const HAZARD_SOUND: u16 = 0x12;

/// Declares Climhazzard's sprite bank and its dispatch entry.
pub(crate) static CLIMHAZZARD: EffectScript = EffectScript {
    name: "climhazzard",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/hazard.s",
        SpriteTextures::Single("ff7/data/battle/climb.tex"),
        SpriteFrames::Range { start: 0, end: 6 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Climhazzard),
};

/// Plays the flash, the rising sprite and the sword ribbon, then reveals the results.
#[derive(Clone, Copy)]
struct Climhazzard;

/// Defines the age that raises the screen overlay.
const FLASH_AGE: u32 = 36;

/// Defines the age that plays the sprite and fades the overlay.
const SPRITE_AGE: u32 = 37;

/// Defines the overlay fade duration in battle frames.
const OVERLAY_FADE: NonZeroU8 = match NonZeroU8::new(5) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Defines the age that starts the ribbon.
const RIBBON_AGE: u32 = 56;

/// Defines the age that plays the strike sound.
const STRIKE_AGE: u32 = 59;

/// Defines the age that reveals every result and ends the effect.
const REVEAL_AGE: u32 = 79;

/// Defines the ribbon: fifteen emitting frames with four sections each and a ten-frame fade.
const RIBBON: TrailRecipe = TrailRecipe {
    subdivision: 4,
    profile: TrailProfile {
        width: Vec2::ONE,
        tail: Vec4::new(0.0, 0.0, 0.0, 1.0),
        head: Vec4::new(color::flat(255), 0.0, color::flat(128), 1.0),
    },
    ..TrailRecipe::new(
        15,
        10,
        TrailSource::Edges {
            left: EffectAnchor::source_local(PointSelection::Index(0), Vec3::ZERO),
            // Native local (0, 0, -1000) is (0, 0, 10) in the Bevy-converted root joint frame.
            right: EffectAnchor::source_local(PointSelection::Index(0), Vec3::new(0.0, 0.0, 10.0)),
        },
    )
};

impl EffectBehavior for Climhazzard {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        match age {
            FLASH_AGE => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }))?,
            SPRITE_AGE => {
                // Native local (0, 0, -500) is (0, 0, 5) in the Bevy-converted root joint frame.
                let anchor =
                    EffectAnchor::source_local(PointSelection::Index(0), Vec3::new(0.0, 0.0, 5.0));
                effect.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor {
                        // Native view-ray offset -1000 moves the sprite 10 units toward the camera.
                        radial: AnchorRadial::Fixed { distance: -10.0 },
                        ..anchor.clone()
                    },
                    // Native Q12 scale 0x1800 is 0x1800 / 0x1000 = 1.5.
                    scale: SpriteScale::uniform(1.5),
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    ..SpriteRecipe::DEFAULT
                }))?;
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: OVERLAY_FADE,
                }))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    HAZARD_SOUND,
                    anchor,
                )))?;
            }
            RIBBON_AGE => effect.start(EffectOperation::Trail(RIBBON))?,
            STRIKE_AGE => effect.start(EffectOperation::sound(SoundRecipe::at(
                0x1b,
                EffectAnchor::source(PointSelection::Index(0)),
            )))?,
            REVEAL_AGE => {
                context.reveal_recipients()?;
                return Ok(Flow::Return);
            }
            _ => {}
        }
        Ok(Flow::Running)
    }
}
