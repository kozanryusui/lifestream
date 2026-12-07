//! Defines Braver's shine, sword trail and impact.
//!
//! [`Braver`] runs a branch for each result recipient, all starting together.
//! The shine plays in front of the acting actor's weapon, the trail follows its
//! swing and the impact plays at the recipient when its result shows.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 10..=19 | Draws shine frame `age - 10` at native `(0, 0, -400)` in the weapon frame of this tick. |
//! | 17 | Starts the sword trail; it records the weapon edge without drawing. |
//! | 18..=36 | Draws a textured trail quad between the weapon edges of this frame and the previous frame. |
//! | 26 | Plays the seven-frame impact and sound `0x1b` at the recipient, reveals its result and raises the white screen overlay. |
//! | 27 | Fades the overlay in one frame. |
//! | 38 | Ends the branch after the trail finishes. |
//!
//! # Sword trail
//!
//! The edge runs from the weapon origin to native weapon-local `(0, 0, -800)`,
//! which converts to Bevy `(0, 0, 8)`. Each quad draws `BLAVER01` palette row 2
//! at full brightness (packet RGB `128`) with additive blending. Its texel
//! coordinates are `(128, 80)` and `(192, 80)` on the current edge and
//! `(128, 0)` and `(192, 0)` on the previous edge, so U runs across the blade
//! and V runs along time. The trail keeps only the latest two edges.
//!
//! # Differences from the original
//!
//! - The original keeps the edges of every Braver trail in a common ring, so
//!   overlapping launches would share history; Lifestream keeps a history per trail.

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ContinuityKey, EffectAnchor, EffectOperation, OverlayRamp, ParticleRecipe,
        PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId,
        TrailQuad, TrailVertex,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::{num::NonZeroU8, sync::Arc};

/// Declares Braver's impact and shine banks and its dispatch entry.
pub(crate) static BRAVER: EffectScript = EffectScript {
    name: "braver",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/blaver.s",
            SpriteTextures::Single("ff7/data/battle/blaver00.tex"),
            SpriteFrames::Range { start: 0, end: 7 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/shining.s",
            SpriteTextures::Single("ff7/data/battle/blaver01.tex"),
            SpriteFrames::Range { start: 0, end: 10 },
            EffectBlend::Additive,
        )),
        EffectAsset::Texture(TextureSource {
            asset: TRAIL_TEXTURE,
            texture: "ff7/data/battle/blaver01.tex",
            palette: palette_row(0x7888) as usize,
        }),
    ],
    entries: &EffectScriptEntry::start(&Braver),
};

/// Plays the shine and trail of the swing and the impact at each recipient.
#[derive(Clone, Copy)]
struct Braver;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the branch age that starts the shine.
const SHINE_AGE: u32 = 10;

/// Defines the shine's frame count; frame `k` draws on branch age `10 + k`.
const SHINE_FRAMES: u32 = 10;

/// Defines the branch age that starts the trail.
const TRAIL_AGE: u32 = 17;

/// Defines the branch age that plays the impact and reveals the result.
const IMPACT_AGE: u32 = 26;

/// Defines the branch age that fades the overlay raised at the impact.
const FLASH_END_AGE: u32 = 27;

/// Defines the branch age at which a recipient branch ends: the trail draws through age 37.
const BRANCH_TICKS: u32 = 38;

/// Identifies the `BLAVER01` trail texture.
const TRAIL_TEXTURE: TextureAssetId = TextureAssetId(0);

/// Defines the trail lifetime: it records on age 0, draws ages 1..=19 and ends at age 20.
const TRAIL_FRAMES: u16 = 20;

/// Lists the trail texel coordinates of the current and the previous weapon edge.
const TRAIL_TEXELS: [[Vec2; 2]; 2] = [
    [Vec2::new(128.0, 80.0), Vec2::new(192.0, 80.0)],
    [Vec2::new(128.0, 0.0), Vec2::new(192.0, 0.0)],
];

/// Draws the quad between the latest two weapon edges.
#[derive(Debug)]
struct SwordTrail;

impl QuadTrailBuilder for SwordTrail {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        // The birth frame records its edge without drawing.
        let [.., previous, current] = frame.samples else {
            return Ok(true);
        };
        let mut corners = Vec::with_capacity(4);
        for (sample, texels) in [current, previous].into_iter().zip(&TRAIL_TEXELS) {
            for (point, texel) in sample.iter().zip(texels) {
                corners.push(TrailVertex {
                    position: point.position,
                    // Packet RGB 128 leaves the texel unchanged.
                    color: Vec4::ONE,
                    texel: *texel,
                });
            }
        }
        if let Ok(corners) = <[TrailVertex; 4]>::try_from(corners) {
            quads.push(TrailQuad(corners));
        }
        Ok(true)
    }
}

impl EffectBehavior for Braver {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if let Some(frame) = age
                .checked_sub(SHINE_AGE)
                .filter(|frame| *frame < SHINE_FRAMES)
            {
                // A one-frame sprite per shine frame samples the weapon frame of this
                // tick and continues the shine of the previous tick.
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    continuity: Some(ContinuityKey(0)),
                    sprite: SpriteRecipe {
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(frame as usize),
                            ticks: 1,
                        },
                        // Native weapon-local Z -400 converts to Bevy Z 4.
                        anchor: EffectAnchor::source_local(
                            PointSelection::Weapon,
                            Vec3::new(0.0, 0.0, 4.0),
                        ),
                        // Native Q12 scale 4000 is 4000 / 4096.
                        scale: SpriteScale::uniform(Q12(4000).to_f32()),
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        ..SpriteRecipe::DEFAULT
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
            match age {
                TRAIL_AGE => branch.start(EffectOperation::QuadTrail(QuadTrailRecipe {
                    texture: Some(TRAIL_TEXTURE),
                    ..QuadTrailRecipe::new(
                        vec![
                            EffectAnchor::source_local(PointSelection::Weapon, Vec3::ZERO),
                            // Native weapon-local Z -800 converts to Bevy Z 8.
                            EffectAnchor::source_local(
                                PointSelection::Weapon,
                                Vec3::new(0.0, 0.0, 8.0),
                            ),
                        ],
                        TRAIL_FRAMES,
                        TRAIL_FRAMES,
                        Arc::new(SwordTrail),
                    )
                }))?,
                IMPACT_AGE => {
                    branch.start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(0),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
                    branch.start(EffectOperation::Sprite(SpriteRecipe {
                        anchor: EffectAnchor::saved(0),
                        assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                        ..SpriteRecipe::DEFAULT
                    }))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x1b,
                        EffectAnchor::saved(0),
                    )))?;
                    branch.start(EffectOperation::RevealRecipient)?;
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates: NonZeroU8::MIN,
                    }))?;
                }
                FLASH_END_AGE => {
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates: NonZeroU8::MIN,
                    }))?
                }
                _ => {}
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
