//! Defines ONPA's sound waves from the acting enemy to each recipient.
//!
//! Spaz Voice and Ultrasound play this effect. [`Onpa`] runs a branch for each
//! result recipient, starting four ticks apart. Each branch sends ten growing
//! wave rings toward the recipient and fans eight hit sprites around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points. |
//! | 0..=9 | Sends a wave ring that travels to the recipient over 20 ticks and grows. |
//! | 16..=23 | Spawns a hit sprite on an arc around the recipient each tick. |
//! | 23 | Reveals the recipient's result. |
//! | 30 | Ends the branch after the last wave arrives; the root returns after the last branch ends. |
//!
//! The hit sprites move in the native X/Y plane, so the arc stands upright
//! around the recipient.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, MotionFacing, MotionPath, MotionPhase, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_battle::authoring::{BATTLE_RATE, BATTLE_SCALE};

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares ONPA's wave mesh, hit sprite bank and its dispatch entry.
pub(crate) static ONPA: EffectScript = EffectScript {
    name: "onpa",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/onpa/onpa_11.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The hit table has no texture of its own and draws from the hitmark page.
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/onpa/jo_c04.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Onpa),
};

/// Plays recipient-spaced sound waves, hit arcs and result reveals.
#[derive(Clone, Copy)]
struct Onpa;

/// Identifies the hit sprite bank.
const HIT: SpriteAssetId = SpriteAssetId(0);

/// Selects the hit palette row: packed palette rows 500 minus the page's palette origin 480.
const HIT_PALETTE: u8 = 20;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of wave rings of a branch, one per tick from age zero.
const WAVES: u32 = 10;

/// Defines a wave's travel and display duration in battle frames.
const WAVE_TICKS: u16 = 20;

/// Defines the branch age at which a recipient branch ends: the last wave starts at age 9.
const BRANCH_TICKS: u32 = WAVES - 1 + WAVE_TICKS as u32 + 1;

/// Defines a wave's travel to the recipient in 20 equal steps.
const WAVE_PHASES: &[MotionPhase] = &[MotionPhase {
    ticks: WAVE_TICKS,
    travel: 1.0 / WAVE_TICKS as f32,
    velocity: Vec3::ZERO,
    acceleration: Vec3::ZERO,
}];

/// Defines a wave's local pose at a dimensionless uniform scale.
///
/// Native Euler X `0x400` is a quarter turn and keeps its sign in Bevy axes;
/// the flight facing follows it.
const fn wave_pose(scale: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            // Quaternion of a PI/2 turn around X: (sin(PI/4), 0, 0, cos(PI/4)).
            rotation: Quat::from_xyzw(0.707_106_77, 0.0, 0.0, 0.707_106_77),
            scale: Vec3::splat(scale),
            ..Transform::IDENTITY
        },
        ..MeshSample::IDENTITY
    }
}

impl EffectBehavior for Onpa {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x118,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The source uses the actor's attacker selector and the recipient its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(8)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if age < WAVES {
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::saved(0),
                    motion: Some(MeshMotion::Travel(MotionPath {
                        target: EffectAnchor::saved(1),
                        offset: Vec3::ZERO,
                        facing: MotionFacing::Tangent,
                        phases: Cow::Borrowed(WAVE_PHASES),
                    })),
                    mesh: MeshAssetId(0),
                    // Native Q12 scale starts at 0x800 and grows by 400 per tick: 0.5 + 19 * 400 / 4096 at age 19.
                    animation: MeshAnimation::Tween {
                        ticks: WAVE_TICKS,
                        from: wave_pose(0.5),
                        to: wave_pose(0.5 + 19.0 * Q12(400).to_f32()),
                        color_delay: 0,
                    },
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            if (16..24).contains(&age) {
                // Native angle (age - 16) * 0x200 - 0x400 uses 0x1000 units per turn.
                let angle = ((age - 16) as f32 * 512.0 - 1024.0) * Angle::RADIANS_PER_UNIT;
                // Native speed 60 per tick, floored by the Q12 shift; Y negates in Bevy axes.
                let step = Vec2::new((angle.cos() * 60.0).floor(), -(angle.sin() * 60.0).floor());
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(1).unshifted(),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        assets: SpriteChoice::Fixed(HIT),
                        palettes: SpriteChoice::Fixed(HIT_PALETTE),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
                    distribution: ParticleDistribution::Independent {
                        // The sprite starts ten steps out: 10 * step * 0.01 world units.
                        position: VectorSpread::Fixed {
                            value: (step * 0.1).extend(0.0),
                        },
                        // Native step per tick converts to world units per second.
                        velocity: VectorSpread::Fixed {
                            value: (step * BATTLE_SCALE * BATTLE_RATE).extend(0.0),
                        },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
            if age == 23 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
