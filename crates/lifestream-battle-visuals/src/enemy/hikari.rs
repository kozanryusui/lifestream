//! Defines HIKARI's and HIKARI3's eye flash from the acting enemy to each recipient.
//!
//! Darkeye, Triclops, Stop Eye and Stare Down play [`HIKARI`](crate::enemy::hikari::HIKARI) with a
//! white screen overlay. Heatwing, Eyesight, Petrif-Eye and Red Light play
//! [`HIKARI3`](crate::enemy::hikari::HIKARI3) with a red screen overlay and dim hit sprites.
//! [`Hikari`] runs a branch for each result recipient, starting four ticks apart. Each branch
//! flashes a glow at the source, blacks out the scene for two ticks, shows the screen overlay and
//! bursts hit sprites at the recipient.
//!
//! | Branch age | Behavior |
//! | --- | --- |
//! | 0 | Spawns the source glow at Q12 scale `0x1800`. |
//! | 2 | Fades the arena to black and hides every actor for two ticks. |
//! | 4 | HIKARI: raises the white screen overlay over 15 ticks. |
//! | 4..=34 | HIKARI3: adds the red screen overlay. |
//! | 20 | HIKARI: lowers the white overlay over 15 ticks. |
//! | 30 | Reveals the recipient's result and plays sound `0x95` at the recipient. |
//! | 31..=34 | Spawns two hit sprites near the recipient each tick: HIKARI at Q12 scale `0x2000`, HIKARI3 at Q12 scale `0x1800` and gray 64. |
//! | 40 | Ends the branch. |
//!
//! The root plays sound `0x6b` at the source on age 0.
//!
//! # Red overlay
//!
//! The HIKARI3 overlay adds red `(I, 0, 0)` to the screen. The intensity
//! starts at 0 and rises by `0xff / 15 = 17` per tick, so ages 4..=19 draw
//! `0..=255`. Age 20 resets it to 255 and the step to `-17`, so ages 20..=34
//! draw `255..=17`; the overlay ends when the intensity reaches zero.
//!
//! # Differences
//!
//! - The native source glow sits 100 units from the source point in a
//!   direction that comes from uninitialized owner and child words; the
//!   definition places the glow at the source point (uninitialized values).
//! - HIKARI's white overlay is scene-wide, so a later branch restarts the rise
//!   of an earlier one.
//! - HIKARI3 keeps the overlay intensity and step and the hidden-actor save
//!   buffer in shared words, so overlapping branches reset and step each
//!   other's overlay. Heatwing, Eyesight, Petrif-Eye and Red Light select a
//!   single recipient, so a cast has one branch and this never shows. With
//!   several recipients, which only the inspector produces, Lifestream gives
//!   each branch its own overlay and actor lease.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ArenaFadeRecipe, ArenaTarget, EffectAnchor,
        EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        OverlayRamp, ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale,
        StageCoincident, StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::{borrow::Cow, num::NonZeroU8};

/// Declares HIKARI's glow and hit sprite banks and its dispatch entry.
pub(crate) static HIKARI: EffectScript = EffectScript {
    name: "hikari",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            GLOW.0,
            "ff7/data/battle/special/hikari/hikari1.s",
            SpriteTextures::Single("ff7/data/battle/special/hikari/hikari1.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/hikari/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/hikari/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Hikari {
        overlay: Overlay::White,
    }),
};

/// Declares HIKARI3's glow and hit sprite banks, its overlay quad and its dispatch entry.
pub(crate) static HIKARI3: EffectScript = EffectScript {
    name: "hikari3",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            GLOW.0,
            "ff7/data/battle/special/hikari3/hikari1.s",
            SpriteTextures::Single("ff7/data/battle/special/hikari3/hikari1.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x7848 selects row `0x7848 >> 6 = 481`, the origin
        // of the texture's only palette, so the row is 0.
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/hikari3/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/hikari3/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(RED_OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&Hikari {
        overlay: Overlay::Red,
    }),
};

/// Identifies the source glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);
/// Identifies the recipient hit bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Identifies HIKARI3's red overlay quad.
const RED_OVERLAY: MeshAssetId = MeshAssetId(2);

/// Selects the screen overlay and the hit sprite look of a cast.
#[derive(Clone, Copy)]
enum Overlay {
    /// HIKARI: the scene-wide white overlay; hit sprites at Q12 scale `0x2000`.
    White,
    /// HIKARI3: a branch-owned red overlay quad; hit sprites at Q12 scale `0x1800` and gray 64.
    Red,
}

/// Plays recipient-spaced eye flashes, screen overlays and result reveals.
#[derive(Clone)]
struct Hikari {
    /// Selects the cast's overlay and hit sprite look.
    overlay: Overlay,
}

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

/// Defines the white overlay rise and fall duration in battle frames.
const OVERLAY_TICKS: NonZeroU8 = match NonZeroU8::new(15) {
    Some(ticks) => ticks,
    None => NonZeroU8::MIN,
};

impl EffectBehavior for Hikari {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x6b,
                    EffectAnchor::source(PointSelection::Attachment(9)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            match (age, &self.overlay) {
                (0, _) => branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::source(PointSelection::Attachment(9)).unshifted(),
                    // Native Q12 scale 0x1800 is 1.5.
                    scale: SpriteScale::uniform(1.5),
                    assets: SpriteChoice::Fixed(GLOW),
                    ..SpriteRecipe::DEFAULT
                }))?,
                (2, _) => {
                    // Native arena fade 0x1000 is full black; it clears at age 4.
                    branch.start(EffectOperation::ArenaFade {
                        recipe: ArenaFadeRecipe {
                            samples: Cow::Borrowed(&[1.0, 1.0]),
                            color: Vec3::ZERO,
                        },
                        target: ArenaTarget::Mix,
                    })?;
                    branch.start(EffectOperation::LeaseActors {
                        kind: ActorLeaseKind::Hide,
                        lease: ActorLease {
                            selection: StageSelection::Group(ActorGroup::All),
                            coincident: StageCoincident::Exclude,
                            ticks: 2,
                        },
                    })?;
                }
                (4, Overlay::White) => {
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates: OVERLAY_TICKS,
                    }))?
                }
                (4, Overlay::Red) => branch.start(EffectOperation::Mesh(red_overlay()))?,
                (20, Overlay::White) => {
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates: OVERLAY_TICKS,
                    }))?
                }
                (30, _) => {
                    branch.start(EffectOperation::RevealRecipient)?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x95,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )))?;
                }
                _ => {}
            }
            if (31..35).contains(&age) {
                let (scale, color) = match self.overlay {
                    // Native Q12 scale 0x2000 is 2.0.
                    Overlay::White => (SpriteScale::uniform(2.0), SpriteRecipe::DEFAULT.color),
                    // Native Q12 scale 0x1800 is 1.5; native gray 64.
                    Overlay::Red => (
                        SpriteScale::uniform(1.5),
                        SpriteColor::gray(color::modulation(64)),
                    ),
                };
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                        scale,
                        color,
                        assets: SpriteChoice::Fixed(HIT),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 2,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-5.0, -4.99, -4.99),
                            max: Vec3::new(4.99, 5.0, 5.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Defines HIKARI3's red overlay of a branch: intensity `I` drawn as additive RGB `(I, 0, 0) / 255`.
fn red_overlay() -> MeshRecipe {
    // 16 rising draws `17 * k` for k in 0..=15, then 15 falling draws from 255 to 17.
    let samples: Vec<MeshSample> = (0..16)
        .map(|step| 17 * step)
        .chain((0..15).map(|step| 255 - 17 * step))
        .map(|intensity| MeshSample {
            display_mix: Vec4::new(color::flat(intensity), 0.0, 0.0, 1.0),
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: RED_OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
