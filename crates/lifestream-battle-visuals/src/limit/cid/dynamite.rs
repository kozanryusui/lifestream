//! Defines Dynamite's lit stick, its throw, the explosion and the debris.
//!
//! [`Dynamite`] runs a single timeline for the whole recipient group. The stick
//! stays in the acting actor's hand, then flies toward the recipients' target
//! center, where the explosion plays on the ground. The actor stream owns the
//! throw motion.
//!
//! The held stick tilts by the hand joint's Euler angles in the published
//! motion frame. Each angle converts to truncated degrees, and the degree value
//! counts as a `0x1000`-per-turn word, so the tilt is at most about 32 degrees. The fuse sparks offset from the fuse in world axes. The thrown
//! stick moves by a truncated twentieth of the horizontal distance per frame
//! and by a vertical speed of `-200` that gains `20` per frame, so it ends 200
//! native units above its throw height.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 17..=69 | Draws the `KAYAKU` stick at the acting actor's hand point. |
//! | 42..=69 | Draws ten one-pixel spark lines and ten spark points per frame at the stick's fuse. |
//! | 42 | Plays sound `0x116` at the acting actor. |
//! | 70..=89 | Throws the turning stick toward the target center; it draws ten spark lines and points per frame. |
//! | 90..=119 | Draws the growing `DYNAMITE` explosion and twenty bouncing `B_PIECE` pieces at the target center on the ground; plays sound `0xfa`. |
//! | 110 | Reveals every result. |
//! | 120 | Ends the effect. |

use crate::native::{acceleration, native, world_float};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        LinePath, LineRecipe, LineSegment, LineVertex, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, ParticleResponse,
        PointSelection, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

const EXPLOSION_SOUND: u16 = 0xfa;

/// Declares the stick and explosion meshes, the debris bank and the dispatch entry.
pub(crate) static DYNAMITE: EffectScript = EffectScript {
    name: "dynamite",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/kayaku.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/dynamite.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/b_piece.s",
            SpriteTextures::Single("ff7/data/battle/b_piece.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Dynamite),
};

/// Plays the stick, the throw and the explosion and reveals every result.
#[derive(Clone, Copy)]
struct Dynamite;

/// Defines the age that starts drawing the held stick.
const HOLD_AGE: u32 = 17;

/// Defines the age that starts the fuse sparks and plays the fuse sound: held age 25.
const FUSE_AGE: u32 = 42;

/// Defines the age that throws the stick.
const THROW_AGE: u32 = 70;

/// Defines the throw duration in battle frames.
const THROW_TICKS: u16 = 20;

/// Defines the age that starts the explosion.
const BLAST_AGE: u32 = 90;

/// Defines the explosion and debris duration in battle frames.
const BLAST_TICKS: u32 = 30;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 110;

/// Defines the age that ends the effect.
const END_AGE: u32 = 120;

/// Identifies the frame at the acting actor's hand.
const HAND: usize = 0;

/// Identifies the world-axis frame at the held stick's fuse.
const FUSE_FRAME: usize = 1;

/// Identifies the world-axis frame at the world origin.
const WORLD: usize = 2;

/// Identifies the world-axis frame at the recipients' target center on the ground.
const CENTER: usize = 3;

/// Defines the attachment selector of the hand that holds the stick.
const HAND_POINT: usize = 6;

/// Defines the attachment selector of the point that throws the stick.
const THROW_POINT: usize = 9;

/// Identifies the visual slot of the thrown stick.
const THROWN: usize = 0;

/// Defines the number of sparks born per frame.
const SPARKS: u32 = 10;

/// Defines the stick's compiled Q12 scale `0xc00`, which is 0.75.
const STICK_SCALE: f32 = Q12(0xc00).to_f32();

/// Defines the stick center: native offset `(20, -50, -30)` from the hand point converts to
/// Bevy `(0.2, 0.5, 0.3)` in the tilted hand frame.
const STICK: Vec3 = Vec3::new(
    20.0 * BATTLE_SCALE,
    50.0 * BATTLE_SCALE,
    30.0 * BATTLE_SCALE,
);

/// Defines the fuse in the unscaled stick basis: native `(0, -180, 0)` converts to Bevy `(0, 1.8, 0)`.
const FUSE: Vec3 = Vec3::new(0.0, 180.0 * BATTLE_SCALE, 0.0);

/// Defines the spark color: raw RGB `(128, 64, 0)`, which untextured lines and points draw without doubling.
const SPARK_COLOR: Vec3 = color::flat_rgb(IVec3::new(128, 64, 0));

/// Lists the debris groups that pieces select at birth.
const PIECE_GROUPS: [usize; 3] = [0, 1, 2];

/// Returns the hand tilt words from the acting actor's hand joint.
///
/// Each joint angle converts to truncated degrees, `angle * 360 / 0x1000`, and
/// the result counts as a native angle word. A missing source, joint or motion
/// frame gives no tilt.
fn hand_tilt(context: &EffectContext) -> IVec3 {
    context
        .source_angles(HAND_POINT)
        .map_or(IVec3::ZERO, |angles| {
            (angles.as_vec3() * 360.0 / 4096.0).as_ivec3()
        })
}

/// Returns the held stick's rotation in the hand frame for the hand `tilt` words.
///
/// The stick subtracts 600 from the native pitch and 400 from the native roll
/// and composes the words as `Rx * Ry * Rz`.
fn held_rotation(tilt: IVec3) -> Quat {
    euler_xyz(tilt - IVec3::new(600, 0, 400))
}

/// Returns a frame with world axes whose origin is `offset` from the world origin.
fn world_frame(slot: usize, offset: Vec3) -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(slot),
        origin: EffectAnchor::INVOCATION,
        axes: Vec3::ZERO,
        heading: FrameHeading::Direction(Vec3::Z),
        offset,
        reach: None,
        floor: false,
    })
}

/// Returns the thrown stick's poses from native `start` toward the native `center`.
///
/// The horizontal step is the truncated twentieth of the distance. The vertical
/// speed starts at `-200` and gains `20` per frame. Each pose draws before the
/// step. The yaw is the heading toward the center plus `0x400`, a quarter turn;
/// the roll falls by `0x200` per frame.
fn throw_samples(start: IVec3, center: IVec3) -> Vec<MeshSample> {
    let offset = center - start;
    let step = IVec3::new(offset.x / 20, 0, offset.z / 20);
    // The heading is in truncated 0x1000-per-turn units.
    let heading = ((offset.x as f32).atan2(offset.z as f32).to_degrees() * 4096.0 / 360.0) as i32;
    let mut position = start;
    let mut vertical = -200;
    (0..i32::from(THROW_TICKS))
        .map(|age| {
            let sample = MeshSample {
                transform: Transform {
                    translation: world_float(position),
                    rotation: euler_xyz(IVec3::new(0, heading + 0x400, -0x200 * age)),
                    scale: Vec3::splat(STICK_SCALE),
                },
                ..MeshSample::IDENTITY
            };
            position += step + IVec3::new(0, vertical, 0);
            vertical += 20;
            sample
        })
        .collect()
}

/// Returns a random spark offset in the anchor's axes.
///
/// The native direction is local `+Z` turned by a pitch and a yaw of
/// `0..0x1000` each, composed as `Ry * Rx`; the native length is
/// `100 + random % 100` units.
fn spark_offset(random: &mut SmallRng) -> Vec3 {
    let pitch = random.random_range(0..0x1000);
    let yaw = random.random_range(0..0x1000);
    let length = random.random_range(100..200) as f32 * BATTLE_SCALE;
    // Native local +Z is Bevy -Z.
    euler_yxz(IVec3::new(pitch, yaw, 0)) * Vec3::NEG_Z * length
}

/// Returns the sparks of a frame at the fuse `anchor`.
///
/// Each of the ten sparks draws for one frame: an additive one-pixel line from
/// the fuse, black, to a random offset, raw `(128, 64, 0)`, and a point of the
/// same color at a second random offset.
fn sparks(random: &mut SmallRng, anchor: EffectAnchor) -> EffectOperation {
    let segments: Vec<_> = (0..SPARKS)
        .flat_map(|_| {
            let end = spark_offset(random);
            let point = spark_offset(random);
            [
                [(Vec3::ZERO, Vec3::ZERO), (end, SPARK_COLOR)],
                [(point, SPARK_COLOR), (point, SPARK_COLOR)],
            ]
        })
        .map(|ends| LineSegment {
            delay: 0,
            path: LinePath::Samples(Arc::from([
                ends.map(|(position, color)| LineVertex { position, color })
            ])),
        })
        .collect();
    EffectOperation::Lines(LineRecipe::new(anchor, segments.into()))
}

impl EffectBehavior for Dynamite {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let center = context.origin;
            let mut effect = context.branch(None, 0);
            effect.start(world_frame(WORLD, Vec3::ZERO))?;
            effect.start(world_frame(CENTER, center))?;
        }
        if (HOLD_AGE..THROW_AGE).contains(&age) {
            let tilt = hand_tilt(context);
            let mut effect = context.branch(None, 0);
            // The stick center offset turns by the hand tilt without the stick's own turn.
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(HAND),
                origin: EffectAnchor::source(PointSelection::Attachment(HAND_POINT)),
                axes: Vec3::ONE,
                heading: FrameHeading::Facing,
                offset: euler_xyz(tilt) * STICK,
                reach: None,
                floor: false,
            }))?;
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(0),
                anchor: EffectAnchor::frame(HAND, Vec3::ZERO),
                animation: MeshAnimation::Samples(Arc::from([MeshSample {
                    transform: Transform {
                        rotation: held_rotation(tilt),
                        scale: Vec3::splat(STICK_SCALE),
                        ..Transform::IDENTITY
                    },
                    ..MeshSample::IDENTITY
                }])),
                // The stick continues its draw of the previous tick as the hand moves.
                continuity: Some(ContinuityKey(0)),
                ..MeshRecipe::DEFAULT
            }))?;
            if age >= FUSE_AGE {
                // The fuse ignores the stick's scale; the sparks use world axes from the fuse.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FUSE_FRAME),
                    origin: EffectAnchor::frame(HAND, held_rotation(tilt) * FUSE),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                let sparks = sparks(
                    &mut context.random,
                    EffectAnchor::frame(FUSE_FRAME, Vec3::ZERO),
                );
                context.branch(None, 0).start(sparks)?;
            }
        }
        if age == FUSE_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x116,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        if age == THROW_AGE {
            let center = native(context.origin);
            let start = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(THROW_POINT).cloned().flatten())
                .map(native);
            // An actor without the throw point throws nothing.
            if let Some(start) = start {
                context
                    .branch(None, 0)
                    .start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(0),
                        anchor: EffectAnchor::frame(WORLD, Vec3::ZERO),
                        visual: Some(VisualSlot(THROWN)),
                        animation: MeshAnimation::Samples(throw_samples(start, center).into()),
                        ..MeshRecipe::DEFAULT
                    }))?;
            }
        }
        if (THROW_AGE..BLAST_AGE).contains(&age) {
            // The visual point is in the stick basis before its 0.75 scale.
            let fuse = EffectAnchor::visual(THROWN, FUSE / STICK_SCALE);
            let sparks = sparks(&mut context.random, fuse);
            context.branch(None, 0).start(sparks)?;
        }
        if age == BLAST_AGE {
            let anchor = EffectAnchor::frame(CENTER, Vec3::ZERO);
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(EXPLOSION_SOUND)))?;
            // The explosion turns by 32 native units of yaw per frame, a Bevy turn in the
            // opposite direction. Its Q12 scale is 0x400 + age * 200 and its black mix is age * 120.
            let samples: Vec<_> = (0..BLAST_TICKS)
                .map(|age| MeshSample {
                    transform: Transform {
                        rotation: Quat::from_rotation_y(
                            -((32 * age) as f32) * Angle::RADIANS_PER_UNIT,
                        ),
                        scale: Vec3::splat(Q12((0x400 + age * 200) as i32).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age * 120) as i32).to_f32()),
                    ..MeshSample::IDENTITY
                })
                .collect();
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(1),
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }))?;
            effect.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Random(&PIECE_GROUPS),
                        ticks: BLAST_TICKS as u16,
                    },
                    // Native intensity 128 holds through age 22, then is 16 * (30 - age),
                    // which reaches 16 at age 29.
                    color: SpriteColor::Fade {
                        from: Vec4::ONE,
                        to: Vec4::new(0.125, 0.125, 0.125, 1.0),
                        start: 22,
                        end: 29,
                    },
                    anchor: anchor.unshifted(),
                    // Native Q12 scale 0x800 is 0.5.
                    scale: SpriteScale::uniform(0.5),
                    // The native roll rises by 0x200 per frame, a Bevy roll in the opposite direction.
                    rotation: SpriteRotation {
                        phase: SpriteAngle::Fixed { angle: 0.0 },
                        speed: -angular_rate(0x200 as f32),
                    },
                    ..SpriteRecipe::DEFAULT
                },
                count: 20,
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed { value: Vec3::ZERO },
                    // Native (0, -300 + 2 * (random % 50) - 50, 0) points up with 252..=350
                    // units per frame, tilted about native X and Z by up to 400 angle units.
                    velocity: VectorSpread::TiltedAxis {
                        axis: Dir3::Y,
                        magnitude: Vec2::new(252.0, 350.0) * BATTLE_SCALE * BATTLE_RATE,
                        spread: Vec3::new(
                            400.0 * Angle::RADIANS_PER_UNIT,
                            0.0,
                            400.0 * Angle::RADIANS_PER_UNIT,
                        ),
                    },
                },
                // Native gravity +20 per frame squared points down.
                acceleration: acceleration(IVec3::new(0, 20, 0)),
                // Pieces below the ground return to it and reflect their vertical speed.
                response: ParticleResponse::Plane {
                    height: 0.0,
                    restitution: 1.0,
                },
                integrator: ParticleIntegrator::PositionFirst,
                ..ParticleRecipe::DEFAULT
            }))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= END_AGE))
    }
}
