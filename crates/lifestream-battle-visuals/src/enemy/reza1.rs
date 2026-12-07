//! Defines REZA1's laser beam from the acting enemy to each recipient.
//!
//! Laser Cannon, Mono Laser, Paralaser and Laser play this effect. [`Reza1`]
//! runs a branch for each result recipient, starting a tick apart. Each branch
//! fires a textured beam from the source to the recipient with a glow at both
//! ends.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points. |
//! | 3 | Fires the beam and the source glow for eight ticks and plays the laser sound. |
//! | 7 | Reveals the recipient's result and plays the hit sprite for eight ticks. |
//! | 11 | Ends the branch after the beam; the root returns after the last branch ends. |
//!
//! The beam is a camera-facing strip 5.12 world units wide: the native screen
//! half-width `256 * focal / depth` pixels is 256 native units at any depth.
//! Its texture scrolls across the width by a 32-texel band per tick. The
//! native source glow and sound read uninitialized positions; the definition
//! uses the source point.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, MeshTexture, PointSelection, SoundRecipe, SpanAxis,
        SpanRecipe, SpanRoll, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe,
        TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use std::sync::Arc;

/// Declares REZA1's beam strip and texture, glow banks and its dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static REZA1: EffectScript = EffectScript {
    name: "reza1",
    assets: &[
        // The strip spans a unit length along X and the beam width along Y; V covers a 32-texel band.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(0),
            size: Vec2::new(1.0, BEAM_WIDTH),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::new(1.0, 32.0 / 256.0),
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        // The beam packet's palette word 0x7808 selects row (0x7808 >> 6) - 480 = 0.
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/laser02.tex",
            palette: 0,
        }),
        // Packed palette rows 481 give row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: GLOW_PALETTE,
            ..SpriteSource::new(
                GLOW.0,
                "ff7/data/battle/special/reza1/maru.s",
                SpriteTextures::Single("ff7/data/battle/laser01.tex"),
                SpriteFrames::Range { start: 0, end: 3 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 480 give row 0.
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/reza1/hit1.s",
            SpriteTextures::Single("ff7/data/battle/laser00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Reza1),
};

/// Plays recipient-spaced laser beams and result reveals.
#[derive(Clone, Copy)]
struct Reza1;

/// Identifies the source glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);
/// Identifies the recipient hit bank.
const HIT: SpriteAssetId = SpriteAssetId(1);

/// Selects the source glow palette row.
const GLOW_PALETTE: u8 = 1;

/// Defines the beam's full width in Bevy world units: twice 256 native units at 0.01.
const BEAM_WIDTH: f32 = 512.0 * BATTLE_SCALE;

/// Defines the beam and glow duration in battle frames.
const TICKS: u16 = 8;

/// Defines the branch age that fires the beam.
const FIRE_AGE: u32 = 3;

/// Defines the branch age that reveals the result.
const HIT_AGE: u32 = 7;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = FIRE_AGE + TICKS as u32;

/// Starts successive recipient branches a tick apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Defines the endpoint sprites' camera-ray offset: native -200 at 0.01.
const GLOW_RADIAL: AnchorRadial = AnchorRadial::Fixed {
    distance: -200.0 * BATTLE_SCALE,
};

impl EffectBehavior for Reza1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The source uses the actor's tenth selector and the recipient its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(9)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if age == FIRE_AGE {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x3a,
                    EffectAnchor::saved(0),
                )))?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor {
                        radial: GLOW_RADIAL,
                        ..EffectAnchor::saved(0)
                    },
                    playback: SpritePlayback::Cycle { ticks: TICKS },
                    assets: SpriteChoice::Fixed(GLOW),
                    palettes: SpriteChoice::Fixed(GLOW_PALETTE),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
            // The texture is a flipbook of eight 32-texel frames: orb, growing beam,
            // full beam and break-up. A one-frame clip per age shows each frame
            // whole; interpolated offsets would show halves of two frames.
            if let Some(frame @ 0..TICKS) = age
                .checked_sub(FIRE_AGE)
                .and_then(|frame| u16::try_from(frame).ok())
            {
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    texture: MeshTexture::Image(TextureAssetId(0)),
                    anchor: EffectAnchor::saved(0),
                    motion: Some(MeshMotion::Span(SpanRecipe {
                        target: EffectAnchor::saved(1),
                        axis: SpanAxis::X,
                        length: 1.0,
                        offset: Vec3::ZERO,
                        roll: SpanRoll::Camera {
                            normal: SpanAxis::Z,
                        },
                    })),
                    mesh: MeshAssetId(0),
                    // Native V rows start at age * 32 of 256 texels. The centered strip
                    // moves half its unit length along X so that it starts at the source.
                    animation: MeshAnimation::Samples(Arc::from([MeshSample {
                        transform: Transform::from_xyz(0.5, 0.0, 0.0),
                        texture_offset: Vec2::new(0.0, f32::from(frame) / 8.0),
                        ..MeshSample::IDENTITY
                    }])),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            if age == HIT_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor {
                        radial: GLOW_RADIAL,
                        ..EffectAnchor::saved(1)
                    },
                    assets: SpriteChoice::Fixed(HIT),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
