//! Defines Mindblow's muzzle charge, inward sparks and impact burst.
//!
//! [`Mindblow`] runs a branch for each result recipient, all starting together.
//! The charge and the inward sparks come from [`super::charged_shot`] and follow the
//! acting actor's weapon. The burst starts at the recipient's first attachment
//! point and flies on in the acting actor's facing direction.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x28` at the acting actor. |
//! | 0..=21 | Draws two spinning `MIND` charge meshes at native `(0, 0, -180)` in the weapon frame. |
//! | 0..=13 | Births two `M_BRAKE` sparks that converge on native `(-180, -180, -180)` in the weapon frame. |
//! | 21 | Raises the white screen overlay in one frame. |
//! | 22 | Fades the overlay over two frames and reveals the result. |
//! | 22..=24 | Births 20 burst sparks at the recipient. |
//! | 44 | Ends the branch. |

use super::charged_shot::{self, native_path, CHARGE_TICKS, INWARD_TICKS};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, OverlayRamp, ParticleIntegrator, ParticleRecipe,
        ParticleResponse, PointSelection, SoundRecipe, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::num::NonZeroU8;

/// Declares the opaque and additive charge meshes, the spark bank and the dispatch entry.
pub(crate) static MINDBLOW: EffectScript = EffectScript {
    name: "mindblow",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 200 precedes world-unit conversion.
            scale: 200.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/mind.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/mind.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/m_brake.s",
            SpriteTextures::Single("ff7/data/battle/m_break.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Mindblow),
};

/// Plays the charge and the inward sparks at the weapon and the burst at each recipient.
///
/// Action bindings must supply at least one result recipient. The acting actor
/// must have weapon geometry.
#[derive(Clone, Copy)]
struct Mindblow;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the age that raises the screen overlay.
const FLASH_AGE: u32 = 21;

/// Defines the age that reveals the result and births the first burst sparks.
const IMPACT_AGE: u32 = 22;

/// Defines the number of ages that birth burst sparks, ages 22 through 24.
const BURST_TICKS: u32 = 3;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 44;

/// Defines the overlay fade duration in battle frames.
const OVERLAY_FADE: NonZeroU8 = match NonZeroU8::new(2) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Lists the sprite groups that sparks select at birth; group 3 stays unused.
const GROUPS: [usize; 3] = [0, 1, 2];

/// Defines the inward spark: a random group drawn for eight ticks.
const INWARD: SpriteRecipe = SpriteRecipe {
    playback: SpritePlayback::Hold {
        frame: SpriteChoice::Random(&GROUPS),
        ticks: 8,
    },
    // Native RGB 0, 32, 64, 96, then 128 doubles to full intensity at age 4.
    color: SpriteColor::Fade {
        from: Vec4::new(0.0, 0.0, 0.0, 1.0),
        to: Vec4::ONE,
        start: 0,
        end: 4,
    },
    anchor: EffectAnchor::INVOCATION.unshifted(),
    ..SpriteRecipe::DEFAULT
};

/// Defines a burst spark's display lifetime in battle frames.
const BURST_DRAWS: u16 = 15;

/// Defines the burst spark: a random group drawn for 15 ticks at the recipient.
const BURST: SpriteRecipe = SpriteRecipe {
    playback: SpritePlayback::Hold {
        frame: SpriteChoice::Random(&GROUPS),
        ticks: BURST_DRAWS,
    },
    // Native RGB 128 holds through age 5, then falls by 128 / 10 per tick to 13 at age 14.
    color: SpriteColor::Fade {
        from: Vec4::ONE,
        to: Vec4::new(
            color::modulation(13),
            color::modulation(13),
            color::modulation(13),
            1.0,
        ),
        start: 5,
        end: 14,
    },
    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
    // Native Q12 scale 0x800..=0xfff is 0.5 through 0xfff / 0x1000.
    scale: SpriteScale::UniformRange {
        min: Q12(0x800).to_f32(),
        max: Q12(0xfff).to_f32(),
    },
    ..SpriteRecipe::DEFAULT
};

impl EffectBehavior for Mindblow {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0x28,
                        EffectAnchor::source(PointSelection::Index(0)),
                    )))?;
            }
            if age < CHARGE_TICKS {
                // Native Q12 scale is 0x40 + age * 0x1c0 / 22 with integer division.
                let scale = Q12((0x40 + age * 0x1c0 / 22) as i32).to_f32();
                charged_shot::charge(&mut context.branch(Some(recipient), 0), age, scale)?;
            }
            if age < INWARD_TICKS {
                for _ in 0..2 {
                    charged_shot::inward(context, recipient, INWARD.clone())?;
                }
            }
            if age == FLASH_AGE {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates: NonZeroU8::MIN,
                    }))?;
            }
            if age == IMPACT_AGE {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: OVERLAY_FADE,
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if (IMPACT_AGE..IMPACT_AGE + BURST_TICKS).contains(&age) {
                let facing = context
                    .source
                    .as_ref()
                    .context("Mindblow source pose is absent")?
                    .rotation;
                for _ in 0..20 {
                    let speed = context.random.random_range(300..800) as f32;
                    let pitch =
                        context.random.random_range(-512..512) as f32 * Angle::RADIANS_PER_UNIT;
                    let yaw =
                        context.random.random_range(-512..512) as f32 * Angle::RADIANS_PER_UNIT;
                    // Native (0, 0, -speed) turns by the actor's yaw plus `yaw`. Native
                    // local -Z is the actor's forward, so the sparks continue away from the
                    // acting actor. A native yaw is a Bevy yaw in the opposite direction.
                    // Native units per tick convert by 0.01 * 30 to world units per second.
                    // The path uses native units per frame and damps by 0xf00 / 0x1000 with
                    // truncation after each move.
                    let velocity = facing
                        * Quat::from_rotation_y(-yaw)
                        * Quat::from_rotation_x(pitch)
                        * Vec3::new(0.0, 0.0, speed);
                    let path = native_path(velocity, usize::from(BURST_DRAWS), 0xf00, 0);
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::ParticleBurst(ParticleRecipe {
                            sprite: BURST.clone(),
                            // Sparks retire once their motion takes them below native Y zero.
                            response: ParticleResponse::Retire { height: 0.0 },
                            integrator: ParticleIntegrator::Path(path),
                            ..ParticleRecipe::DEFAULT
                        }))?;
                }
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
