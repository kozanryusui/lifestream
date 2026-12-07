//! Defines Demi, whose trail travels from the source to each recipient.
//!
//! [`Demi`] runs a branch per result recipient; branches start eight frames
//! apart. A branch lays 24 `GRAV_1` trail sprites along the line from the
//! source's first attachment to the recipient's, then shows `ELEC_3`
//! electricity and an expanding `GRAV_A` sprite at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves both points; plays sound `0x50` at the source. |
//! | 0..=7 | Starts three trail sprites per age at the next three of 24 steps along the line. |
//! | 7 | Starts the electricity and the expanding sprite for 36 frames; plays sound `0x1e` at the recipient; reveals the result. |
//! | 43 | Ends the branch after both sprites draw their last frame on age 42. |
//!
//! The trail moves in integer native steps `(target - source) / 24` from the
//! source, which can stop short of the recipient.

use super::native_step;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Declares the trail, expanding and electricity sprite banks and the dispatch entry.
pub(crate) static DEMI: EffectScript = EffectScript {
    name: "grav1",
    assets: &[
        // The trail's starting selector 2, 1 or 0 advances by 3 per frame and ends above 4.
        trail(TRAILS[0].0, &[2]),
        trail(TRAILS[1].0, &[1]),
        trail(TRAILS[2].0, &[0, 3]),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x78c8),
            ..SpriteSource::new(
                EXPANDING.0,
                "ff7/data/battle/grav_a.s",
                SpriteTextures::Single("ff7/data/battle/gravid03.tex"),
                // The expanding sprite draws group 1 on each of its 36 ages.
                SpriteFrames::Indices(&[1; SPRITE_TICKS]),
                EffectBlend::Half,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7888),
            ..SpriteSource::new(
                ELECTRIC.0,
                "ff7/data/battle/magic/grav1/elec_3.s",
                SpriteTextures::Pages(&[
                    (44, "ff7/data/battle/gravid00.tex"),
                    (45, "ff7/data/battle/gravid01.tex"),
                    (46, "ff7/data/battle/gravid02.tex"),
                ]),
                // The electricity draws group age % 12 on ages 0..=35.
                SpriteFrames::Indices(&[
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0,
                    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
                ]),
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DEMI_START),
};

/// Declares a trail bank that draws `GRAV_1` groups `frames`.
const fn trail(asset: usize, frames: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: palette_row(0x7908),
        ..SpriteSource::new(
            asset,
            "ff7/data/battle/grav_1.s",
            SpriteTextures::Single("ff7/data/battle/gravid03.tex"),
            SpriteFrames::Indices(frames),
            EffectBlend::Half,
        )
    })
}

/// Lays the trail and starts the recipient sprites, revealing each result at branch age 7.
#[derive(Clone)]
struct Demi {
    /// Integer native trail step per recipient branch in Bevy world units, captured on branch age 0.
    steps: Vec<Vec3>,
}

/// Supplies the state cloned at each Demi invocation.
static DEMI_START: Demi = Demi { steps: Vec::new() };

/// Lists the trail banks for starting selectors 2, 1 and 0.
const TRAILS: [SpriteAssetId; 3] = [SpriteAssetId(0), SpriteAssetId(1), SpriteAssetId(2)];

/// Defines the expanding sprite bank.
const EXPANDING: SpriteAssetId = SpriteAssetId(3);

/// Defines the electricity sprite bank.
const ELECTRIC: SpriteAssetId = SpriteAssetId(4);

/// Starts each recipient branch eight frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(8);

/// Identifies the saved source point.
const SOURCE: usize = 0;

/// Identifies the saved recipient point.
const TARGET: usize = 1;

/// Identifies the unrotated frame at the saved source point.
const TRAIL_FRAME: usize = 0;

/// Defines the branch age that starts the recipient sprites and reveals the result.
const IMPACT_AGE: u32 = 7;

/// Defines the recipient sprite display duration in battle frames.
const SPRITE_TICKS: usize = 36;

/// Builds the expanding sprite's scale and radial samples.
///
/// The Q12 scale starts at `0x200` and grows by a step that starts at `0x2d0`
/// and loses `0x28` per frame. The sprite sits `scale >> 4` native units toward the camera.
fn expanding() -> Arc<SpriteTrack> {
    let mut scale = 0x200;
    let mut step = 0x2d0;
    let samples = (0..SPRITE_TICKS)
        .map(|_| {
            let sample = SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(Q12(scale).to_f32()),
                roll: 0.0,
                radial: RadialSample::Offset {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
            };
            scale += step;
            step -= 0x28;
            sample
        })
        .collect::<Vec<_>>();
    Arc::new(SpriteTrack {
        plane: TrackPlane::Camera,
        samples: samples.into(),
        orientation: SpriteAngle::Fixed { angle: 0.0 },
    })
}

impl EffectBehavior for Demi {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .context("demi requires the source attachment")?
                    .position;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("demi requires each recipient's attachment")?
                    .position;
                self.steps.resize(context.recipients, Vec3::ZERO);
                if let Some(step) = self.steps.get_mut(recipient) {
                    *step = native_step(source, target, 24);
                }
            }
            let trail = self.steps.get(recipient).map_or(Vec3::ZERO, |step| *step);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(SOURCE),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(TRAIL_FRAME),
                    origin: EffectAnchor::saved(SOURCE),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x50,
                    EffectAnchor::saved(SOURCE),
                )))?;
            }
            if age <= IMPACT_AGE {
                for (index, bank) in TRAILS.iter().enumerate() {
                    let step = age as usize * 3 + index;
                    branch.start(EffectOperation::Sprite(SpriteRecipe {
                        assets: SpriteChoice::Fixed(*bank),
                        palettes: SpriteChoice::Fixed(4),
                        anchor: EffectAnchor::frame(TRAIL_FRAME, trail * step as f32).unshifted(),
                        // The Q12 scale is 0x800.
                        scale: SpriteScale::uniform(0.5),
                        ..SpriteRecipe::DEFAULT
                    }))?;
                }
            }
            if age == IMPACT_AGE {
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(ELECTRIC),
                    palettes: SpriteChoice::Fixed(2),
                    // Native offset -200 converts to -2 world units toward the camera.
                    anchor: EffectAnchor {
                        radial: AnchorRadial::Fixed { distance: -2.0 },
                        ..EffectAnchor::saved(TARGET)
                    },
                    ..SpriteRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(EXPANDING),
                    palettes: SpriteChoice::Fixed(3),
                    anchor: EffectAnchor::saved(TARGET).unshifted(),
                    track: Some(expanding()),
                    ..SpriteRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x1e,
                    EffectAnchor::saved(TARGET),
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(
            &SPACING,
            IMPACT_AGE + SPRITE_TICKS as u32,
        )?))
    }
}
