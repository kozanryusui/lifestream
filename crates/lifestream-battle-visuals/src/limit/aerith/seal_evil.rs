//! Defines Seal Evil's converging particles and screen flashes.
//!
//! [`SealEvil`] runs a branch for each result recipient, all starting together,
//! and an invocation-wide sound and overlay timeline. Each recipient branch
//! captures the recipient's attachment point and emits particles that fly toward
//! it from the upper half-space.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x241` at the recipients' center and captures each recipient's attachment point. |
//! | 0..=14 | Births `14 / recipients` (truncated) `RYUUSHI` and `KOUKASEN` particles for each recipient; they draw from the next frame. |
//! | 15 | Reveals each recipient's result. |
//! | 25 | Raises the white screen overlay in one frame and plays sound `0x189` at the center. |
//! | 26 | Fades the overlay over five frames. |
//! | 30 | Raises the overlay in one frame and plays sound `0x189` at the center. |
//! | 31 | Fades the overlay over ten frames. |
//! | 35 | Ends the effect. |
//!
//! # Particles
//!
//! Each particle picks distance `d = 500 + random(500)`, yaw `random(0x1000)` and
//! roll `-random(0x800)` in units of `0x1000` per turn. Its native direction
//! vector is `d * (cos roll * cos yaw, sin roll, -cos roll * sin yaw)`, which
//! always points upward. A particle starts at five times that vector from the
//! captured point and moves by the negated vector on each frame, so it ends one
//! vector away after five frames. Native `(x, y, z)` converts to Bevy
//! `(x, -y, -z) * 0.01`; native units per battle frame convert to particle
//! velocity by `0.01 * 30`, since particle motion advances `1/30` of the
//! velocity per battle frame.
//!
//! | Family | Source group | Orientation | Raw RGB for ages 0..=4 |
//! | --- | --- | --- | --- |
//! | `RYUUSHI` | Random of three | Camera-facing | `0, 64, 128, 64, 0` |
//! | `KOUKASEN` | First | Up axis along the flight line | `0, 64, 128, 86, 43` |
//!
//! Both families use a random Q12 scale of `0x1000..=0x1fff`. Raw RGB `128`
//! displays the source texels unchanged. A particle first draws on the frame
//! after its birth, because the particle pool draws before the emitter births.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, OverlayRamp, ParticleDistribution,
        ParticleFacing, ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::num::NonZeroU8;

const FLASH_SOUND: u16 = 0x189;

/// Declares the streak and billboard sprite banks and the dispatch entry.
pub(crate) static SEAL_EVIL: EffectScript = EffectScript {
    name: "seal-evil",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/koukasen.s",
            SpriteTextures::Single("ff7/data/battle/jaki.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/ryuushi.s",
            SpriteTextures::Single("ff7/data/battle/jaki.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&SEAL_EVIL_START),
};

/// Supplies the state cloned at each Seal Evil invocation.
static SEAL_EVIL_START: SealEvil = SealEvil {
    particles: Vec::new(),
};

/// Emits converging particles at each recipient and flashes the screen twice.
#[derive(Clone)]
struct SealEvil {
    /// Particles born on the current frame with their recipient branch and body index, started on the next frame.
    particles: Vec<(usize, u32, EffectOperation)>,
}

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the number of particle emission frames.
const EMISSION_TICKS: u32 = 15;

/// Defines the total particles of each family per emission frame, split across recipients.
const QUOTA: usize = 14;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 15;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 35;

/// Defines the particle lifetime in battle frames.
const PARTICLE_TICKS: u16 = 5;

/// Lists the `RYUUSHI` display colors from raw gray 0, 64, 128, 64 and 0.
const BILLBOARD_COLORS: [Vec4; 5] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::ONE,
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::new(0.0, 0.0, 0.0, 1.0),
];

/// Lists the `KOUKASEN` display colors from raw gray 0, 64, 128, 86 and 43.
const STREAK_COLORS: [Vec4; 5] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::ONE,
    Vec4::new(
        color::modulation(86),
        color::modulation(86),
        color::modulation(86),
        1.0,
    ),
    Vec4::new(
        color::modulation(43),
        color::modulation(43),
        color::modulation(43),
        1.0,
    ),
];

/// Lists the `RYUUSHI` source groups chosen at random.
const BILLBOARD_FRAMES: [usize; 3] = [0, 1, 2];

/// Defines the overlay fade after the first flash in battle frames.
const FIRST_FADE: NonZeroU8 = match NonZeroU8::new(5) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Defines the overlay fade after the second flash in battle frames.
const SECOND_FADE: NonZeroU8 = match NonZeroU8::new(10) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

impl SealEvil {
    /// Builds a particle with a random native flight vector toward the captured point.
    fn particle(context: &mut EffectContext, streak: bool) -> EffectOperation {
        let distance = 500.0 + context.random.random_range(0..500) as f32;
        let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
        let roll = -Angle(context.random.random_range(0..0x800)).radians();
        // Native (cos roll cos yaw, sin roll, -cos roll sin yaw) with negated Y and Z, times 0.01.
        let vector = Vec3::new(roll.cos() * yaw.cos(), -roll.sin(), roll.cos() * yaw.sin())
            * distance
            * BATTLE_SCALE;
        let (asset, playback, colors) = if streak {
            (
                SpriteAssetId(0),
                SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: PARTICLE_TICKS,
                },
                &STREAK_COLORS,
            )
        } else {
            (
                SpriteAssetId(1),
                SpritePlayback::Hold {
                    frame: SpriteChoice::Random(&BILLBOARD_FRAMES),
                    ticks: PARTICLE_TICKS,
                },
                &BILLBOARD_COLORS,
            )
        };
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(asset),
                playback,
                color: SpriteColor::Steps(colors),
                anchor: EffectAnchor::saved(0).unshifted(),
                // Native Q12 scale 0x1000..=0x1fff is 1.0..=8191 / 4096.
                scale: SpriteScale::UniformRange {
                    min: Q12(0x1000).to_f32(),
                    max: Q12(0x1fff).to_f32(),
                },
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed {
                    value: vector * 5.0,
                },
                // Particle motion advances 1/30 of the velocity per battle frame.
                velocity: VectorSpread::Fixed {
                    value: -vector * BATTLE_RATE,
                },
            },
            facing: streak.then_some(ParticleFacing {
                origin: Vec3::ZERO,
                axes: Vec3::ONE,
                tilt: Vec2::ZERO,
            }),
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for SealEvil {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let quota = QUOTA / context.recipients.max(1);
        // Particles born on the previous frame draw from this frame on.
        for (recipient, body, operation) in self.particles.drain(..) {
            context.branch(Some(recipient), body).start(operation)?;
        }
        for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
            if branch_age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(0),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
            }
            if branch_age < EMISSION_TICKS {
                for birth in 0..quota {
                    for streak in [false, true] {
                        let operation = Self::particle(context, streak);
                        // The quota is at most 14, so the body index fits in u32.
                        self.particles.push((recipient, birth as u32, operation));
                    }
                }
            }
            if branch_age == REVEAL_AGE {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        let mut effect = context.branch(None, 0);
        match age {
            0 => effect.start(EffectOperation::sound(SoundRecipe {
                sound: 0x241,
                placement: SoundPlacement::Recipients,
            }))?,
            25 | 30 => {
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::MIN,
                }))?;
                effect.start(EffectOperation::sound(SoundRecipe::center(FLASH_SOUND)))?;
            }
            26 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: FIRST_FADE,
            }))?,
            31 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: SECOND_FADE,
            }))?,
            _ => {}
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
