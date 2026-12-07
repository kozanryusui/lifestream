//! Defines Pulse of Life's light beams, falling halos and heartbeat bursts.
//!
//! [`PulseOfLife`] runs a branch for each result recipient, all starting
//! together, and an invocation-wide sound and arena timeline. Each branch
//! captures the recipient's attachment point.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures each recipient's attachment point. |
//! | 5 | Plays sound `0x15` at the acting actor's attachment point. |
//! | 56 | Plays sound `0x11e` there, darkens the arena and starts the light beam at each recipient. |
//! | 56..=65 | Births a falling `HL_LIGHT` halo at a random model point of each recipient. |
//! | 97 | Births twenty stacked `KODOU` bursts at each recipient and reveals its result. |
//! | 117 | Ends the effect after the last burst frame. |
//!
//! # Light beam
//!
//! `GL_LIGHT.RSD` at descriptor multiplier `100` and Q12 scale `0x800` faces the
//! camera at the ground below the captured point for 55 frames, moved toward
//! the camera by the recipient's extent. Its Q12 fade
//! falls from `0x1000` to `0x800` over fifteen frames, holds for 25 and rises
//! back over fifteen; with a black tint, brightness is `255 - (fade >> 4)` of
//! raw `255`. The arena darkens to stage fade `0x7ff` over fifteen frames from
//! age 56 and returns over fifteen frames from age 96.
//!
//! # Halos and bursts
//!
//! A halo starts at native offset `(random(200) - 100, -1975 + random(200),
//! random(200) - 100)` from its model point, with a random roll and a Q12 scale
//! of `0x400..=0x7ff`. It falls `75` native units and rolls `0x80` per frame for
//! 25 frames. Brightness rises by raw `128 / 5` per frame for five frames, holds
//! raw `128` and falls over the last five frames while the scale shrinks to zero.
//! Bursts play the ten `KODOU` groups twice each at Q12 scale `0x1000`, `256`
//! native units toward the camera.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteSample, SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const START_SOUND: u16 = 0x15;
const LIGHT_SOUND: u16 = 0x11e;

/// Declares the beam mesh, the halo and burst banks and the dispatch entry.
pub(crate) static PULSE_OF_LIFE: EffectScript = EffectScript {
    name: "pulse-of-life",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/gl_light.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/kodou.s",
            SpriteTextures::Single("ff7/data/battle/kodou.tex"),
            SpriteFrames::Indices(&BURST_FRAMES),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/hl_light.s",
            SpriteTextures::Single("ff7/data/battle/hl_light.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&PulseOfLife),
};

/// Shows the beams and halos at each recipient, then bursts and reveals each result.
#[derive(Clone, Copy)]
struct PulseOfLife;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the age that starts the beams, halos, arena fade and second sound.
const LIGHT_AGE: u32 = 56;

/// Defines the number of halo births for each recipient.
const HALO_COUNT: u32 = 10;

/// Defines the branch age of the burst and the result.
const BURST_AGE: u32 = 97;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 117;

/// Defines the beam lifetime in battle frames.
const BEAM_TICKS: u16 = 55;

/// Defines the halo lifetime in battle frames.
const HALO_TICKS: usize = 30;

/// Defines the halo motion frames.
const HALO_MOTION: usize = 25;

/// Lists the `KODOU` groups in display order: each group shows for two frames.
const BURST_FRAMES: [usize; 20] = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9];

/// Lists the halo brightness for each age: raw `age * 128 / 5`, then `128`, then a five-frame fade.
const HALO_COLORS: [Vec4; HALO_TICKS] = halo_colors();

/// Builds the halo brightness list.
const fn halo_colors() -> [Vec4; HALO_TICKS] {
    let mut colors = [Vec4::ONE; HALO_TICKS];
    let mut age = 0;
    while age < HALO_TICKS {
        let level = if age < 5 {
            age as f32 / 5.0
        } else if age < HALO_MOTION {
            1.0
        } else {
            1.0 - (age - HALO_MOTION) as f32 / 5.0
        };
        colors[age] = Vec4::new(level, level, level, 1.0);
        age += 1;
    }
    colors
}

/// Returns the beam sample for an age: brightness is `1 - (fade >> 4) / 255` of the source color.
fn beam(age: u16) -> MeshSample {
    let age = i32::from(age);
    let fade = if age < 15 {
        0x1000 - age * 0x800 / 15
    } else if age < 40 {
        0x800
    } else {
        0x800 + (age - 40) * 0x800 / 15
    };
    MeshSample {
        // The fade is an inverse control word in 0x800..=0x1000.
        display_mix: color::keep(color::inverse_level(fade)),
        // Native Q12 scale 0x800 is 0.5.
        ..MeshSample::scaled(0.5)
    }
}

/// Returns the arena darkening weight for a frame after age 56: stage fade 0x7ff gives 127 / 255.
fn darkness(age: u16) -> f32 {
    let peak = color::stage_weight(0x7ff);
    let age = f32::from(age);
    if age < 15.0 {
        peak * (age + 1.0) / 15.0
    } else if age < 40.0 {
        peak
    } else {
        peak * (1.0 - (age - 39.0) / 15.0).max(0.0)
    }
}

impl PulseOfLife {
    /// Builds a falling halo with random offset, scale and roll at a random recipient point.
    fn halo(context: &mut EffectContext) -> EffectOperation {
        // Native jitter random(200) - 100 and height -1975 + random(200); Bevy negates Y and Z.
        let offset = Vec3::new(
            (context.random.random_range(0..200) - 100) as f32,
            (1975 - context.random.random_range(0..200)) as f32,
            (100 - context.random.random_range(0..200)) as f32,
        ) * BATTLE_SCALE;
        let scale = 0x400 + context.random.random_range(0..0x400);
        let samples = (0..HALO_TICKS)
            .map(|age| {
                let moved = age.min(HALO_MOTION) as f32;
                SpriteSample {
                    offset: Vec2::ZERO,
                    // The last five frames shrink the scale by a fifth per frame.
                    scale: Vec2::splat(if age < HALO_MOTION {
                        1.0
                    } else {
                        1.0 - (age - HALO_MOTION) as f32 / 5.0
                    }),
                    // Roll 0x80 per frame turns clockwise in the Bevy view.
                    roll: -moved * 0x80 as f32 * Angle::RADIANS_PER_UNIT,
                    radial: RadialSample::Offset { distance: 0.0 },
                }
            })
            .collect::<Vec<_>>();
        // Native Y +75 per frame moves 0.75 world units down.
        let path = (0..HALO_TICKS)
            .map(|age| Vec3::new(0.0, -0.75 * age.min(HALO_MOTION) as f32, 0.0))
            .collect::<Vec<_>>();
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(2)),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: HALO_TICKS as u16,
                },
                color: SpriteColor::Steps(&HALO_COLORS),
                // The random point keeps the recipient's extent as its camera-ray offset.
                anchor: EffectAnchor::recipient(PointSelection::Random),
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Random,
                    speed: 0.0,
                },
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: offset },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for PulseOfLife {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let actor = EffectAnchor::source(PointSelection::Attachment(0));
        let mut effect = context.branch(None, 0);
        match age {
            5 => effect.start(EffectOperation::sound(SoundRecipe::at(
                START_SOUND,
                actor.clone(),
            )))?,
            LIGHT_AGE => {
                effect.start(EffectOperation::sound(SoundRecipe::at(LIGHT_SOUND, actor)))?;
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned((0..BEAM_TICKS).map(darkness).collect()),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                })?;
            }
            _ => {}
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
            if branch_age == LIGHT_AGE {
                // The native view offset is the negated recipient size: its world extent.
                let extent = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .map_or(0.0, |point| point.extent);
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(0),
                        anchor: EffectAnchor::saved(0).ground(),
                        motion: Some(MeshMotion::Camera),
                        animation: MeshAnimation::Samples(
                            (0..BEAM_TICKS)
                                .map(|age| MeshSample {
                                    radial: -extent,
                                    ..beam(age)
                                })
                                .collect(),
                        ),
                        ..MeshRecipe::DEFAULT
                    }))?;
            }
            if (LIGHT_AGE..LIGHT_AGE + HALO_COUNT).contains(&branch_age) {
                let operation = Self::halo(context);
                context
                    .branch(Some(recipient), branch_age - LIGHT_AGE)
                    .start(operation)?;
            }
            if branch_age == BURST_AGE {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        // Native view-ray offset -256 moves the bursts 2.56 units toward the camera.
                        anchor: EffectAnchor {
                            radial: AnchorRadial::Fixed { distance: -2.56 },
                            ..EffectAnchor::saved(0)
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 20,
                    ..ParticleRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
