//! Defines WLASER, two laser beams from the acting enemy to each recipient.
//!
//! [`Wlaser`] runs a branch for each result recipient, starting four ticks
//! apart. Effect `0x5b` (Hidden Artillery, W Laser, W-Laser) plays it. The
//! root plays sound `0x3a` at the acting enemy on age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the recipient point and fires the `REZA1` beams from the attacker selectors 6 and 7. |
//! | 4..=7 | Spawns a `MARU` impact within native `[-400, 399]` of the recipient point each tick. |
//! | 8..=15 | Spawns a `JO_C04` and a `BAKU1` impact within native `[-600, 599]` each tick. |
//! | 10 | Reveals the recipient's result and plays sound `0xfa` at the recipient. |
//! | 35 | Ends the branch; the root returns after the last branch ends. |
//!
//! The impacts first draw on the tick after their spawn: the original runs
//! their pool before the branch's own update. They stay at their spawn
//! position, face the camera at Q12 scale `0x2000` and play their table
//! groups once (3, 6 and 16 groups).
//!
//! # Beams
//!
//! A beam is the `REZA1` table drawn as a world sheet at its attacker point.
//! It plays one group per tick for 8 ticks. The sheet turns by the native
//! direction basis of the line to the recipient point, then by native Euler
//! `(0, -0x400, 0)`, so the sheet's X axis follows the line. Its Q12 X scale
//! is `trunc(distance * 0x1000 / 2000)` with the 3D native distance narrowed
//! to sixteen bits; its Y scale is `0x4000`.

use crate::direction_basis;
use crate::native::native_vec;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteOrientation, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;

/// Declares the WLASER beams and impacts.
pub(crate) static WLASER: EffectScript = EffectScript {
    name: "wlaser",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&Wlaser),
};

/// Lists the beam, `MARU`, `JO_C04` and `BAKU1` banks.
///
/// Palette rows are each table's packed palette `>> 6` minus the palette
/// origin 480. `JO_C04` has no texture of its own and draws from the
/// `seffect3` page.
static ASSETS: [EffectAsset; 4] = [
    // Packed palette 0x7808 gives row 0.
    EffectAsset::Sprite(SpriteSource::new(
        BEAM.0,
        "ff7/data/battle/special/wlaser/reza1.s",
        SpriteTextures::Single("ff7/data/battle/wlaser02.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    )),
    // Packed palette 0x7848 gives row 1.
    EffectAsset::Sprite(SpriteSource {
        palette: 1,
        ..SpriteSource::new(
            1,
            "ff7/data/battle/special/wlaser/maru.s",
            SpriteTextures::Single("ff7/data/battle/wlaser01.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )
    }),
    // Packed palette 0x7d07 gives row 20.
    EffectAsset::Sprite(SpriteSource {
        palette: 20,
        ..SpriteSource::new(
            2,
            "ff7/data/battle/special/wlaser/jo_c04.s",
            SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )
    }),
    // Packed palette 0x7888 gives row 2.
    EffectAsset::Sprite(SpriteSource {
        palette: 2,
        ..SpriteSource::new(
            3,
            "ff7/data/battle/special/wlaser/baku1.s",
            SpriteTextures::Single("ff7/data/battle/wlaser00.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )
    }),
];

/// Identifies the beam bank.
const BEAM: SpriteAssetId = SpriteAssetId(0);

/// Lists the impact variants: bank, palette row and native offset half range.
const IMPACTS: [(SpriteAssetId, u8, f32); 3] = [
    (SpriteAssetId(1), 1, 400.0),
    (SpriteAssetId(2), 20, 600.0),
    (SpriteAssetId(3), 2, 600.0),
];

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 35;

/// Slot of the saved recipient point.
const RECIPIENT_SLOT: usize = 0;

/// Plays recipient-spaced laser beams, impacts and result reveals.
#[derive(Clone, Copy)]
struct Wlaser;

impl EffectBehavior for Wlaser {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x3a,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let target = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map(|point| point.position);
            let beams = if age == 0 {
                [6, 7].map(|selector| {
                    let source = context
                        .source
                        .as_ref()
                        .and_then(|source| source.attachments.get(selector).cloned().flatten());
                    source
                        .zip(target)
                        .and_then(|(source, target)| beam(selector, source, target))
                })
            } else {
                [None, None]
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(RECIPIENT_SLOT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start_all(beams.into_iter().flatten())?;
            }
            // The impacts start a tick after their spawn age.
            let variants: &[usize] = match age {
                5..=8 => &[0],
                9..=16 => &[1, 2],
                _ => &[],
            };
            for variant in variants {
                if let Some((asset, palette, range)) = IMPACTS.get(*variant).cloned() {
                    // Native offsets [-range, range - 1] per axis become world units at 0.01, with Y and Z negated.
                    let (low, high) = (-range * BATTLE_SCALE, (range - 1.0) * BATTLE_SCALE);
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::saved(RECIPIENT_SLOT).unshifted(),
                            assets: SpriteChoice::Fixed(asset),
                            palettes: SpriteChoice::Fixed(palette),
                            // Native Q12 scale 0x2000 is 2.0.
                            scale: SpriteScale::uniform(2.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(low, -high, -high),
                                max: Vec3::new(high, -low, -low),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
            if age == 10 {
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Builds the beam from the attacker selector `selector` toward the recipient.
///
/// `source` and `target` are Bevy world positions. Returns `None` when the
/// line has no horizontal extent.
fn beam(selector: usize, source: Vec3, target: Vec3) -> Option<EffectOperation> {
    // Each native difference narrows to sixteen bits.
    let difference = native_vec(target - source);
    let narrow = |value: f32| f32::from(value.round() as i16);
    let difference = Vec3::new(
        narrow(difference.x),
        narrow(difference.y),
        narrow(difference.z),
    );
    let basis = direction_basis(difference)?;
    let distance = narrow(difference.length());
    let length = (distance * 4096.0 / 2000.0).trunc() / 4096.0;
    let rotation = from_native_matrix(&basis) * euler_yxz(IVec3::new(0, -0x400, 0));
    let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
    Some(EffectOperation::Sprite(SpriteRecipe {
        anchor: EffectAnchor::source(PointSelection::Attachment(selector)).unshifted(),
        assets: SpriteChoice::Fixed(BEAM),
        // Native Q12 scale (length, 0x4000) gives Y scale 4.0.
        scale: SpriteScale::Fixed {
            scale: Vec2::new(length, 4.0),
        },
        orientation: SpriteOrientation::Euler {
            basis: SpriteBasis::Frame(BasisFrame::Anchor),
            angles: VectorSpread::Fixed {
                value: Vec3::new(x, y, z),
            },
            rates: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..SpriteRecipe::DEFAULT
    }))
}
