//! Defines Cross Slash's three glyphs and their afterimages at each recipient.
//!
//! [`CrossSlash`] runs a branch for each result recipient, all starting together.
//! Each branch saves the recipient point and stamps the three strokes of the
//! glyph over it. When the result shows, every glyph breaks into eight growing,
//! turning afterimages.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the recipient point. |
//! | 5, 15, 26 | Stamps glyph 0, 1 and 2; each shrinks from scale 4 to 1 and brightens over four ticks. |
//! | 9, 19, 30 | Plays sounds `0x12`, `0x12` and `0x1b` at the recipient. |
//! | 37 | Reveals the recipient's result and plays sound `0x21`; the glyphs stop. |
//! | 37..=44 | Each glyph births an afterimage per tick. |
//! | 47 | Ends the branch after the last afterimage finishes. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, PointSelection, RadialSample, SoundRecipe,
        SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteRotation, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::sync::Arc;

/// Declares the three glyph banks and Cross Slash's dispatch entry.
pub(crate) static CROSS_SLASH: EffectScript = EffectScript {
    name: "cross-slash",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/one.s",
            SpriteTextures::Single("ff7/data/battle/kyogiri.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/two.s",
            SpriteTextures::Single("ff7/data/battle/kyogiri.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/three.s",
            SpriteTextures::Single("ff7/data/battle/kyogiri.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&CrossSlash),
};

/// Stamps the glyph at each recipient and reveals its result at age 37.
#[derive(Clone, Copy)]
struct CrossSlash;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the branch ages that stamp glyph banks 0, 1 and 2.
const GLYPH_AGES: [u32; 3] = [5, 15, 26];

/// Defines the branch age that reveals the result and starts the afterimages.
const BREAK_AGE: u32 = 37;

/// Defines the afterimages each glyph births on consecutive ticks.
const AFTERIMAGES: u32 = 8;

/// Defines the branch age at which a recipient branch ends: the last afterimage
/// starts at age 44 with display age 5 and finishes its age 7 at branch age 46.
const BRANCH_TICKS: u32 = 47;

impl EffectBehavior for CrossSlash {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            for (bank, birth) in GLYPH_AGES.iter().enumerate() {
                if age == *birth {
                    branch.start(EffectOperation::Sprite(glyph(bank, BREAK_AGE - birth)))?;
                }
                if (BREAK_AGE..BREAK_AGE + AFTERIMAGES).contains(&age) {
                    branch.start(EffectOperation::Sprite(afterimage(bank, age - BREAK_AGE)))?;
                }
            }
            let sound = match age {
                9 | 19 => Some(0x12),
                30 => Some(0x1b),
                BREAK_AGE => Some(0x21),
                _ => None,
            };
            if let Some(sound) = sound {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    sound,
                    EffectAnchor::saved(0),
                )))?;
            }
            if age == BREAK_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Defines a glyph stamp from `bank` that displays for `ticks` until the break.
///
/// Over its first four ticks the glyph shrinks from Q12 scale `0x4000` by `0x3000 / 4`
/// per tick and its raw RGB rises by `128 / 4` per tick; raw RGB doubles on screen.
fn glyph(bank: usize, ticks: u32) -> SpriteRecipe {
    let samples: Vec<_> = (0..ticks)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(if age < 4 {
                4.0 - 0.75 * age as f32
            } else {
                1.0
            }),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    SpriteRecipe {
        anchor: EffectAnchor::saved(0),
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: ticks as u16,
        },
        color: SpriteColor::Fade {
            from: Vec4::new(0.0, 0.0, 0.0, 1.0),
            to: Vec4::ONE,
            start: 0,
            end: 4,
        },
        track: Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        ..SpriteRecipe::DEFAULT
    }
}

/// Defines afterimage `phase` from 0 through 7 of the glyph from `bank`.
///
/// The afterimage starts at display age `floor(3 * phase / 4)` and shows through
/// age 7. Its Q12 scale is `0x1000 + floor(phase * 0x6fff / 8)` and it turns by
/// `phase * 0x100` native angle units (4096 per turn). Raw RGB `128 - age * 16`
/// doubles on screen, clamped to full brightness.
fn afterimage(bank: usize, phase: u32) -> SpriteRecipe {
    let start = phase * 3 / 4;
    let brightness = |age: u32| color::modulation((128 - age * 16) as i32);
    SpriteRecipe {
        anchor: EffectAnchor::saved(0),
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: (8 - start) as u16,
        },
        color: SpriteColor::Fade {
            from: Vec3::splat(brightness(start)).extend(1.0),
            to: Vec3::splat(brightness(7)).extend(1.0),
            start: 0,
            end: (7 - start) as u16,
        },
        scale: SpriteScale::uniform(1.0 + Q12((phase * 0x6fff / 8) as i32).to_f32()),
        rotation: SpriteRotation {
            // Native view Y reverses, so a positive native roll becomes negative camera-local Z.
            phase: SpriteAngle::Fixed {
                angle: -((phase * 0x100) as f32) * Angle::RADIANS_PER_UNIT,
            },
            speed: 0.0,
        },
        ..SpriteRecipe::DEFAULT
    }
}
