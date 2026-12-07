//! Defines Highwind's missile volleys, their trails and the closing laser.
//!
//! [`Highwind`] runs a single timeline. At age 0 it captures two world-aligned
//! frames: one on the ground below the acting actor's base position and one at
//! the recipients' target center on the ground. Missiles fly from 4000
//! native units above the first frame to points around the second frame. The
//! actor stream owns the acting actor's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the source and center frames. |
//! | 53 | Plays sound `0x21b`. |
//! | 60..=89, 102..=131 | Launches a `MISSO` missile on every age that is not a multiple of 3, forty in total. |
//! | 69, 111 | Plays sound `0x223`. |
//! | 69, 72, ..., 93 and 111, 114, ..., 135 | Reveals the next of eighteen result occurrences. |
//! | 140 | Sends every selected actor a target event for its first result; starts the `LEAZER` beam, the screen flash and sixteen frames of outward-leaning `FIR_2` flames; plays sound `0x7c`. |
//! | 170 | Ends the effect. |
//!
//! Each missile flies for ten frames. It births a `FIR_1` trail sprite at
//! each new position. Where it ends, the missile requests an `EXPLO_1` sprite
//! blast. The blast table addresses texture pages 46 and 47, and a sprite table
//! with more than one page draws only from texture streams that the effect
//! installs for each page. Highwind installs none, so the blast draws nothing
//! and Lifestream does not birth it.
//!
//! The screen flash at age 140 is an additive grey quad of raw intensity 240
//! that falls by 15 per frame for sixteen frames.
//!
//! # Differences from the original
//!
//! - At age 140 the original sends every selected actor a target event that
//!   shows its first result again, with that result's stale resource values.
//!   Lifestream sends the events, but a delivered result plays only once, so
//!   the repeated number and its stale resource commit do not show
//!   (stale-snapshot side effect).

use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, LockRelease, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        MotionFacing, MotionPath, MotionPhase, ParticleDistribution, ParticleRecipe,
        PointSelection, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAssetId, SpriteBasis,
        SpriteChoice, SpriteColor, SpriteOrientation, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2};

/// Declares the missile and beam meshes, the trail and flame banks and the dispatch entry.
pub(crate) static HIGHWIND: EffectScript = EffectScript {
    name: "highwind",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/misso.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle/limit3/hiwind"),
            cull: false,
            ..MeshSource::new(
                1,
                "ff7/data/battle/leazer.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/fir_1.s",
            SpriteTextures::Single("ff7/data/battle/wind00.tex"),
            // The trail waits two frames, then draws group `age - 2`.
            SpriteFrames::Indices(&[0, 0, 0, 1, 2, 3, 4, 5]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/fir_2.s",
            SpriteTextures::Single("ff7/data/battle/wind00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(FLASH),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&HIGHWIND_START),
};

/// Supplies the state cloned at each Highwind invocation.
static HIGHWIND_START: Highwind = Highwind {
    missiles: Vec::new(),
};

/// Launches the missiles and plays the closing beam.
#[derive(Clone)]
struct Highwind {
    /// Invocation-owned missiles in launch order.
    missiles: Vec<Missile>,
}

/// Retains a missile's launch age.
#[derive(Clone, Copy)]
struct Missile {
    /// Invocation age at launch in battle frames.
    launch: u32,
}

/// Identifies the screen flash quad.
const FLASH: usize = 2;

/// Identifies the frame on the ground below the acting actor.
const SOURCE_FRAME: usize = 0;

/// Identifies the frame on the ground below the recipients' center.
const CENTER_FRAME: usize = 1;

/// Defines the missile flight duration in battle frames.
const FLIGHT_TICKS: u32 = 10;

/// Defines the age that starts the beam, the flash and the flames.
const BEAM_AGE: u32 = 140;

/// Defines the beam duration in battle frames.
const BEAM_TICKS: u32 = 20;

/// Defines the number of flame birth frames.
const FLAME_TICKS: u32 = 16;

/// Defines the age that ends the effect.
const END_AGE: u32 = 170;

/// Defines the missile start height: native Y -4000 is Bevy Y 40.
const LAUNCH_HEIGHT: f32 = 4000.0 * BATTLE_SCALE;

/// Defines the missile end height.
///
/// The native Y speed starts at 600 down and loses 60 per frame, so ten
/// frames move it by `600 * 10 - 60 * 45 = 3300`: native Y -700 is Bevy Y 7.
const END_HEIGHT: f32 = 700.0 * BATTLE_SCALE;

/// Lists the trail colors: native RGB 0 before the first draw, 128 on the first draw and 32 afterward.
static TRAIL_COLORS: [Vec4; 8] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::ONE,
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
];

/// Reports whether a missile launches at `age`.
fn launches(age: u32) -> bool {
    ((60..90).contains(&age) || (102..132).contains(&age)) && !age.is_multiple_of(3)
}

/// Returns the result occurrence revealed at `age`, counted from zero.
fn occurrence(age: u32) -> Option<usize> {
    let index = |start: u32, end: u32| {
        (start..end)
            .contains(&age)
            .then(|| age - start)
            .filter(|offset| offset % 3 == 0)
            .map(|offset| (offset / 3) as usize)
    };
    index(69, 96).or_else(|| index(111, 138).map(|index| index + 9))
}

/// Returns a frame with world-aligned axes on the ground below `origin`.
fn ground_frame(slot: usize, origin: EffectAnchor) -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(slot),
        origin: origin.ground(),
        axes: Vec3::ONE,
        heading: FrameHeading::Direction(Vec3::Z),
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    })
}

/// Returns a sprite of bank `asset` at `anchor` plus world offset `offset`, turned by `orientation`.
fn sprite(
    asset: usize,
    anchor: EffectAnchor,
    offset: Vec3,
    scale: f32,
    orientation: SpriteOrientation,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            anchor: anchor.unshifted(),
            scale: SpriteScale::uniform(scale),
            color: if asset == 0 {
                SpriteColor::Steps(&TRAIL_COLORS)
            } else {
                SpriteColor::Fixed { color: Vec4::ONE }
            },
            orientation,
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl Highwind {
    /// Launches missile `index` at `age` from a point around the source frame.
    ///
    /// The start lies 1000 native units from the acting actor at a random
    /// angle. The end lies on a 4000-unit circle around the center with
    /// probability 1/3, else in a 3000-unit square around it.
    fn launch(&mut self, context: &mut EffectContext, age: u32) -> Result<()> {
        let index = self.missiles.len();
        let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
        // Native offset (1000 sin, -4000, 1000 cos) converts to Bevy (10 sin, 40, -10 cos).
        let start = Vec3::new(10.0 * angle.sin(), LAUNCH_HEIGHT, -10.0 * angle.cos());
        let end = if context.random.random_range(0..3) == 0 {
            let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            Vec3::new(40.0 * angle.sin(), END_HEIGHT, -40.0 * angle.cos())
        } else {
            // Native offsets -1500..=1499 are -15..=14.99 world units.
            Vec3::new(
                context.random.random_range(-1500..1500) as f32 * BATTLE_SCALE,
                END_HEIGHT,
                -context.random.random_range(-1500..1500) as f32 * BATTLE_SCALE,
            )
        };
        let mut effect = context.branch(None, 0);
        effect.start(EffectOperation::CaptureAnchor {
            slot: AnchorSlot(2 * index),
            anchor: EffectAnchor::frame(SOURCE_FRAME, start),
        })?;
        effect.start(EffectOperation::CaptureAnchor {
            slot: AnchorSlot(2 * index + 1),
            anchor: EffectAnchor::frame(CENTER_FRAME, end),
        })?;
        // The compiled missile basis turns 0x400 about native Y, which puts the
        // nose on local -X; a Bevy turn of -90 degrees about Y moves it onto local -Z.
        let samples: Vec<_> = (0..FLIGHT_TICKS)
            .map(|_| MeshSample {
                transform: Transform {
                    rotation: Quat::from_rotation_y(-FRAC_PI_2),
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: Vec3::splat(2.0),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            })
            .collect();
        effect.start(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(0),
            anchor: EffectAnchor::frame(SOURCE_FRAME, start),
            animation: MeshAnimation::Samples(samples.into()),
            motion: Some(MeshMotion::Travel(MotionPath {
                target: EffectAnchor::frame(CENTER_FRAME, end),
                offset: Vec3::ZERO,
                facing: MotionFacing::Tangent,
                // The travel covers the start-to-end line in ten frames. The remaining
                // native Y offset from that line is 300 n - 30 n^2 down after n frames,
                // which is Bevy 0.3 n^2 - 3 n: -3 * 30 = -90 units per second and
                // 0.6 * 30 * 30 = 540 units per second squared.
                phases: Cow::Owned(vec![MotionPhase {
                    ticks: FLIGHT_TICKS as u16,
                    travel: 1.0 / FLIGHT_TICKS as f32,
                    velocity: Vec3::new(0.0, -90.0, 0.0),
                    acceleration: Vec3::new(0.0, 540.0, 0.0),
                }]),
            })),
            ..MeshRecipe::DEFAULT
        }))?;
        self.missiles.push(Missile { launch: age });
        Ok(())
    }
}

impl EffectBehavior for Highwind {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            // The battle lock ends when the owner returns.
            effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                END_AGE as u16,
            )))?;
            effect.start(ground_frame(
                SOURCE_FRAME,
                EffectAnchor::source(PointSelection::Placement),
            ))?;
            // The invocation position is the target-mask center on the ground.
            effect.start(ground_frame(CENTER_FRAME, EffectAnchor::INVOCATION))?;
        }
        let sound = match age {
            53 => Some((0x21b, SoundChannel::Channel2)),
            69 | 111 => Some((0x223, SoundChannel::Channel1)),
            BEAM_AGE => Some((0x7c, SoundChannel::Channel1)),
            _ => None,
        };
        if let Some((sound, channel)) = sound {
            context.branch(None, 0).start(EffectOperation::Sound {
                voice: SoundVoice::Channel(channel),
                recipe: SoundRecipe::center(sound),
            })?;
        }
        if launches(age) {
            self.launch(context, age)?;
        }
        for (index, missile) in self.missiles.iter().enumerate() {
            let Some(flight) = age.checked_sub(missile.launch) else {
                continue;
            };
            if flight < FLIGHT_TICKS {
                // The trail sprite appears at the position after this frame's move.
                let step = (flight + 1) as f32;
                let fraction = step / FLIGHT_TICKS as f32;
                let drop = Vec3::new(0.0, 0.3 * step * step - 3.0 * step, 0.0);
                context.branch(None, 0).start(sprite(
                    0,
                    EffectAnchor::between(2 * index, 2 * index + 1, fraction),
                    drop,
                    // Native Q12 scale 0x1c00 is 1.75.
                    1.75,
                    SpriteOrientation::Camera,
                ))?;
            }
        }
        if let Some(index) = occurrence(age).filter(|index| *index < context.recipients) {
            context
                .branch(Some(index), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        if age == BEAM_AGE {
            // Every selected actor receives a target event for its first result.
            let firsts: Vec<_> = context
                .outcomes
                .iter()
                .enumerate()
                .filter(|(_, outcome)| outcome.first)
                .map(|(recipient, _)| recipient)
                .collect();
            for first in firsts {
                context
                    .branch(Some(first), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
            // The beam's Q12 X/Z scale is (20 - age) * 1600; its Y scale stays 0x4000.
            let samples: Vec<_> = (0..BEAM_TICKS)
                .map(|age| {
                    let width = Q12(((BEAM_TICKS - age) * 1600) as i32).to_f32();
                    MeshSample {
                        transform: Transform::from_scale(Vec3::new(width, 4.0, width)),
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(1),
                anchor: EffectAnchor::frame(CENTER_FRAME, Vec3::ZERO),
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }))?;
            // The grey flash draws raw 240 and loses 15 per frame for sixteen frames.
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(FLASH),
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(
                    (0..FLAME_TICKS)
                        .map(|age| MeshSample {
                            display_mix: Vec3::splat(color::flat((240 - 15 * age) as i32))
                                .extend(1.0),
                            ..MeshSample::IDENTITY
                        })
                        .collect(),
                ),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if (BEAM_AGE..BEAM_AGE + FLAME_TICKS).contains(&age) {
            for _ in 0..3 {
                let yaw = context.random.random_range(0..0x1000);
                // The native pitch `-500 - random % 500` leans the flame outward by 44 to 88 degrees.
                let pitch = -500 - context.random.random_range(0..500);
                let angle = Angle(yaw).radians();
                // Native offset (1000 sin, 0, 1000 cos) converts to Bevy (10 sin, 0, -10 cos).
                let offset = Vec3::new(10.0 * angle.sin(), 0.0, -10.0 * angle.cos());
                // The flame keeps the native Euler (pitch, yaw, 0) image of its up axis
                // and turns about it toward the camera.
                let orientation = SpriteOrientation::Euler {
                    basis: SpriteBasis::Axis(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: sprite_euler(Vec3::new(pitch as f32, yaw as f32, 0.0)),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                };
                // Native Q12 scale 0x4000 is 4.0.
                context.branch(None, 0).start(sprite(
                    1,
                    EffectAnchor::frame(CENTER_FRAME, Vec3::ZERO),
                    offset,
                    4.0,
                    orientation,
                ))?;
            }
        }
        Ok(Flow::until(age >= END_AGE))
    }
}
