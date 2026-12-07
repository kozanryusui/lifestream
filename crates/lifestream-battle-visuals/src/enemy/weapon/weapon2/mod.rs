//! Defines WEAPON2, the sand whirl that Whirlsand opens around the party and the spiral that pulls the recipient under.
//!
//! Whirlsand plays [`WEAPON2`](crate::enemy::weapon::weapon2::WEAPON2) (enemy effect `0x95`).
//! [`Weapon2`] owns every child and draws in a world-axis frame. The grid center lies at native
//! `(0, 0, -2000)`; [`grid`] computes the grid, [`motion`] the particles and the spiral.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the camera program. |
//! | 5 | Copies the arena into a 128 by 256 image; starts the two `ANT1` grid copies, the particle emitter and the party staging; plays sound group `0x105`, `0x17f`, `0x27e`. |
//! | 6..=124 | Draws the captured arena on the grid, at grid ages `1..=119`. |
//! | 20 | Reveals every recipient. |
//! | 80..=94 | Fades the party recipients to black; they leave the display on 95. |
//! | 125 | The image ends; the last particles retire through 128. |
//!
//! # Grid
//!
//! The arena image comes from the fixed view rows `(0x400, 0, 0)`,
//! `(0, 0, -0x800)` and `(0, 0x400, 0)` with translation `(0, 0, 0x2000)`,
//! composed with the effect transform, translation `(0, 0, -2000)`: the
//! composed translation is `(0, -0x800 * -2000 >> 12, 0x2000) = (0, -1000, 8192)`.
//! The 256-texel image height uses focal length `0x200`: fov `2 * atan(128 / 512)`.
//! The receiver draws the image opaque, a copy draws `ANT1` additively.
//!
//! | Draw | Grid ages | Texture | Turn |
//! | --- | --- | --- | --- |
//! | Receiver | `1..=119` | Arena image, coordinates scaled by the amplitude | None |
//! | First copy | `0..=119` | `ANT1`, grays mixed toward black | Native yaw `0x100 * age` |
//! | Second copy | `0..=119` | As the first copy | Native yaw `0x80 * age` |
//!
//! `ANT1` loads with descriptor flags `0x7839` (additive) and packed palette
//! `0x3ff0`: row `(0x3ff0 >> 6) - 255 = 0` of the texture's palette origin 255.
//!
//! # Particles
//!
//! The emitter starts `floor(b / 256)` particles per emitter age with the Q8
//! budget `b` of [`motion`], 241 in total. A particle draws a 2 by 2 window
//! pixel square, one logical pixel, on ages `0..=9` opaque with raw RGB
//! `(128, 128, 64)`, then additively mixed toward the black packed tint by
//! `(age - 10) / 5` on ages `10..=14`. It moves after each draw.
//!
//! # Actors
//!
//! Party members outside the recipients take the receiver height under them
//! at worker ages `1..=118` (ages 6..=123). Party recipients spiral into the
//! grid center from worker age 15 (age 20), turn by `0x100` per age, fade
//! from worker age 75 and leave the display on worker age 90. Their shadows
//! lie on the receiver surface under them.
//!
//! # Camera
//!
//! The camera program runs in the effect transform, native `(0, 0, -2000)`.
//! Both lanes yield for 4 ticks; then the focus is at `(0, 0, 1000)` and the
//! eye at `(-3000, -7000, 10000)` for 30 ticks; they move linearly over 60 and
//! 35 ticks and hold for 10. Linear motion keeps truncated per-tick steps, so
//! the reached points stand in for the nominal ones:
//!
//! | Lane | Nominal | Step | Reached |
//! | --- | --- | --- | --- |
//! | Eye, 60 | `(-8000, -3000, -2000)` | `(-83, 66, -200)` | `(-7980, -3040, -2000)` |
//! | Eye, 35 | `(-10000, -5000, -2000)` | `(-57, -56, 0)` | `(-9975, -5000, -2000)` |
//! | Focus, 60 | `(0, 1000, 0)` | `(0, 16, -16)` | `(0, 960, 40)` |
//! | Focus, 35 | `(0, 0, 0)` | `(0, -27, -1)` | `(0, 15, 5)` |
//!
//! # Differences
//!
//! - The yaw words of the copies and of the spiral never reset, so a cast
//!   continues the angles that the previous cast left. Lifestream starts them
//!   at zero (shared-state side effect between casts).
//! - The receiver inherits the blend and depth state of earlier draws.
//!   Lifestream draws it opaque with depth testing and writing, the pass
//!   defaults. Category: the notes and the code do not determine the state.
//! - The original stages only party slots 0..=2 and reveals only party
//!   recipients; vanilla data never selects an enemy. Lifestream reveals every
//!   recipient on age 20 and stages party recipients only.
//! - Random draws come from the effect's visual stream (randomness details).

mod grid;
mod motion;

use super::super::frames::{world_frame, WORLD};
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::EffectBlend;

use lifestream_battle::authoring::{
    asset::{EffectAsset, FramesSource, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorVisibility, ActorVisibilityFade, CameraCommand, CameraMotion,
        CameraProgramSource, CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor,
        EffectOperation, LockRelease, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        MeshTexture, PointMotion, PointParticle, PointRecipe, PointShape, PolygonBlend,
        ScalarCurve, SoundRecipe, SoundVoice, StageCoincident, StageFollow, StageHinge, StageLevel,
        StageOrigin, StagePhase, StageRecipe, StageRelief, StageSelection, StageShadow, StageSpin,
        TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use motion::{Particle, PARTICLE_AGES};

use anyhow::Result;
use bevy::prelude::*;
use std::{borrow::Cow, ops::Range, sync::Arc};

/// Declares the WEAPON2 grid meshes, the `ANT1` texture and dispatch entry.
pub(crate) static WEAPON2: EffectScript = EffectScript {
    name: "weapon2",
    assets: &[
        EffectAsset::Frames(FramesSource {
            asset: RECEIVER,
            build: grid::receiver,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Frames(FramesSource {
            asset: COPY,
            build: grid::copy,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: ANT1,
            texture: "ff7/data/battle/ant1.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the captured-arena receiver grid.
const RECEIVER: MeshAssetId = MeshAssetId(0);
/// Selects the textured grid copy.
const COPY: MeshAssetId = MeshAssetId(1);
/// Selects `ant1.tex`.
const ANT1: TextureAssetId = TextureAssetId(0);
/// Defines the age that starts the children: grid age 0.
const START_AGE: u32 = 5;
/// Defines the age that reveals the recipients: selected worker age 15.
const REVEAL_AGE: u32 = START_AGE + 15;
/// Defines the age that starts the recipients' fade: selected worker age 75.
const FADE_AGE: u32 = START_AGE + 75;
/// Defines the fade length in battle frames: worker ages `75..=89`.
const FADE_TICKS: u8 = 15;
/// Defines the age after the last image draw; the image ends here.
const END_AGE: u32 = START_AGE + grid::AGES as u32;
/// Defines the camera lifetime: 4 yielded, 135 moving or held ticks and the terminal tick.
const CAMERA_TICKS: u16 = 140;
/// Defines the last worker age of the other party members; age 119 restores their height.
const OTHER_AGES: u16 = 120;
/// Defines the particle color on ages `0..=9`, raw RGB bytes.
const PARTICLE_RGB: Vec3 = Vec3::new(128.0, 128.0, 64.0);

/// Returns a native point as an effect-local Bevy offset: `(x, -y, -z) * 0.01`.
const fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(
        x as f32 * BATTLE_SCALE,
        -(y as f32) * BATTLE_SCALE,
        -(z as f32) * BATTLE_SCALE,
    )
}

/// Defines the camera program in the effect transform; see the module header.
static CAMERA: &[CameraCommand] = &[
    CameraCommand::focus(CameraMotion::Yield(4)),
    CameraCommand::eye(CameraMotion::Yield(4)),
    CameraCommand::eye(CameraMotion::Set(at(-3000, -7000, 10000))),
    CameraCommand::focus(CameraMotion::Set(at(0, 0, 1000))),
    CameraCommand::eye(CameraMotion::Hold(30)),
    CameraCommand::focus(CameraMotion::Hold(30)),
    CameraCommand::eye(CameraMotion::Linear {
        ticks: 60,
        target: at(-7980, -3040, -2000),
    }),
    CameraCommand::focus(CameraMotion::Linear {
        ticks: 60,
        target: at(0, 960, 40),
    }),
    CameraCommand::eye(CameraMotion::Linear {
        ticks: 35,
        target: at(-9975, -5000, -2000),
    }),
    CameraCommand::focus(CameraMotion::Linear {
        ticks: 35,
        target: at(0, 15, 5),
    }),
    CameraCommand::eye(CameraMotion::Hold(10)),
    CameraCommand::focus(CameraMotion::Hold(10)),
    CameraCommand::End,
];

/// Plays the grid, its copies, the particles and the actor staging.
#[derive(Clone)]
struct Weapon2 {
    /// Live particles in birth order.
    particles: Vec<Particle>,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Weapon2 = Weapon2 {
    particles: Vec::new(),
};

/// Returns the grid center anchor in the world frame.
fn center() -> EffectAnchor {
    EffectAnchor::frame(WORLD, world(IVec3::new(0, 0, grid::CENTER_Z))).unshifted()
}

/// Returns a grid mesh clip with a shape weight and a native yaw per tick.
fn grid_mesh(
    mesh: MeshAssetId,
    texture: MeshTexture,
    ages: Range<u16>,
    yaw: i32,
) -> EffectOperation {
    let samples = ages
        .map(|age| MeshSample {
            // Native yaw `y` is Bevy yaw `-y`, 0x1000 units per turn.
            transform: Transform::from_rotation(Quat::from_rotation_y(
                -((yaw * i32::from(age)) & 0xfff) as f32 * Angle::RADIANS_PER_UNIT,
            )),
            shape: f32::from(age),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        texture,
        anchor: center(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the receiver height of the other party members at a worker age and native distance.
fn other_height(age: u16, distance: i32) -> i32 {
    if age == 0 || age >= OTHER_AGES - 1 {
        return 0;
    }
    grid::distance_height(&grid::state(age), distance)
}

/// Returns the staging of the party members outside the recipients.
fn others() -> EffectOperation {
    EffectOperation::StageActors(StageRecipe {
        selection: StageSelection::Outside(ActorGroup::Party),
        coincident: StageCoincident::Exclude,
        anchor: center(),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        follow: StageFollow::Off,
        phases: Cow::Owned(vec![StagePhase {
            ticks: OTHER_AGES,
            level: StageLevel {
                relief: Some(StageRelief::Distance(other_height)),
                ..StageLevel::NONE
            },
            shadow: StageShadow::Surface,
            ..StagePhase::HOLD
        }]),
    })
}

/// Returns the spiral staging of a selected recipient from its saved native position and poses.
fn spiral(saved: IVec3, poses: &[motion::SpiralPose]) -> EffectOperation {
    let phases = poses
        .iter()
        .map(|pose| StagePhase {
            ticks: 1,
            shift: world(pose.position) - world(saved),
            spin: StageSpin {
                // Native yaw `y` is Bevy yaw `-y`.
                yaw: ScalarCurve {
                    start: -Angle(pose.yaw).radians(),
                    linear: 0.0,
                    quadratic: 0.0,
                },
                ..StageSpin::NONE
            },
            shadow: StageShadow::Surface,
            ..StagePhase::HOLD
        })
        .collect::<Vec<_>>();
    EffectOperation::StageActors(StageRecipe {
        selection: StageSelection::Recipient,
        coincident: StageCoincident::Exclude,
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        follow: StageFollow::Off,
        phases: Cow::Owned(phases),
    })
}

impl Weapon2 {
    /// Emits the particles of an emitter age, draws every live particle and moves it.
    fn particles(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let age = context.age;
        if (START_AGE..END_AGE).contains(&age) {
            motion::emit(
                (age - START_AGE) as u16,
                &mut context.random,
                &mut self.particles,
            );
        }
        let mut opaque = Vec::new();
        let mut additive = Vec::new();
        for particle in &mut self.particles {
            let (color, pool) = if particle.age < 10 {
                (PARTICLE_RGB, &mut opaque)
            } else {
                // The packet mixes toward the black tint by (age - 10) * 0x1000 / 5 and rounds.
                let black = Q12::ratio(particle.age - 10, 5).0;
                (
                    (PARTICLE_RGB * (1.0 - Q12(black).to_f32())).round(),
                    &mut additive,
                )
            };
            pool.push(PointParticle {
                position: world(particle.position),
                velocity: Vec3::ZERO,
                colors: Arc::from([color::flat_rgb(color.as_ivec3())]),
            });
            motion::advance(particle);
        }
        self.particles
            .retain(|particle| particle.age < PARTICLE_AGES);
        [
            (opaque, PolygonBlend::Opaque),
            (additive, PolygonBlend::Additive),
        ]
        .into_iter()
        .filter(|(points, _)| !points.is_empty())
        .map(|(points, blend)| {
            EffectOperation::Points(PointRecipe {
                anchor: center(),
                points: points.into(),
                // The 2 by 2 window pixel packet covers one logical pixel.
                shape: PointShape::Square(1.0),
                blend,
                motion: PointMotion::DEFAULT,
                bounds: None,
                viewport: false,
                texture: None,
                eye: false,
            })
        })
        .collect()
    }
}

impl EffectBehavior for Weapon2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations: Vec<(Option<usize>, EffectOperation)> = Vec::new();
        if age == 0 {
            // The battle lock ends when the main worker releases the arena image.
            operations.push((
                None,
                EffectOperation::LockBattle(LockRelease::Ticks(END_AGE as u16)),
            ));
            operations.push((None, world_frame()));
            operations.push((
                None,
                EffectOperation::WordCamera(
                    CameraProgramSource {
                        commands: CAMERA,
                        anchor: center(),
                        follow: false,
                        ticks: CAMERA_TICKS,
                    }
                    .load()?,
                ),
            ));
        }
        if age == START_AGE {
            operations.push((
                None,
                EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    // Rows (0x400, 0, 0), (0, 0, -0x800), (0, 0x400, 0) as columns of Q12 / 0x1000.
                    view: CaptureView::Native {
                        anchor: EffectAnchor::frame(WORLD, Vec3::ZERO).unshifted(),
                        matrix: Mat3::from_cols(
                            Vec3::new(0.25, 0.0, 0.0),
                            Vec3::new(0.0, 0.0, 0.25),
                            Vec3::new(0.0, -0.5, 0.0),
                        ),
                        translation: Vec3::new(0.0, -1000.0, 8192.0),
                        fov: 2.0 * (128.0_f32 / 512.0).atan(),
                    },
                    subject: CaptureSubject::Arena(0),
                    key: false,
                    size: UVec2::new(128, 256),
                    // The image ends on END_AGE, but the effect drains only
                    // after the camera program ends on age CAMERA_TICKS, so the
                    // cap runs from START_AGE to that age.
                    ticks: CAMERA_TICKS - START_AGE as u16,
                }),
            ));
            for sound in [0x105, 0x17f, 0x27e] {
                operations.push((
                    None,
                    EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    },
                ));
            }
            for yaw in [0x100, 0x80] {
                operations.push((
                    None,
                    grid_mesh(COPY, MeshTexture::Image(ANT1), 0..grid::AGES, yaw),
                ));
            }
            operations.push((None, others()));
            // Party recipients spiral; they update in slot order and share the spiral yaw.
            let mut selected: Vec<(usize, u16, IVec3)> = context
                .recipient_points
                .iter()
                .enumerate()
                .filter_map(|(index, point)| {
                    point
                        .as_ref()
                        .filter(|point| point.identity <= 2)
                        .map(|point| (index, point.identity, native(point.placement)))
                })
                .collect();
            selected.sort_by_key(|(_, identity, _)| *identity);
            let saved: Vec<IVec3> = selected.iter().map(|(_, _, saved)| *saved).collect();
            let spirals = motion::spirals(&saved);
            for ((recipient, _, saved), poses) in selected.iter().zip(&spirals) {
                operations.push((Some(*recipient), spiral(*saved, poses)));
            }
        }
        if age == START_AGE + 1 {
            // The image binds from the tick after its capture: grid ages 1..=119.
            operations.push((
                None,
                grid_mesh(
                    RECEIVER,
                    MeshTexture::Capture(CaptureSlot(0)),
                    1..grid::AGES,
                    0,
                ),
            ));
        }
        if age == REVEAL_AGE {
            for recipient in 0..context.recipients {
                operations.push((Some(recipient), EffectOperation::RevealRecipient));
            }
        }
        if age == FADE_AGE {
            for (recipient, point) in context.recipient_points.iter().enumerate() {
                if point.as_ref().is_some_and(|point| point.identity <= 2) {
                    operations.push((
                        Some(recipient),
                        EffectOperation::ActorVisibility(ActorVisibility::Vanish {
                            fade: ActorVisibilityFade {
                                selection: StageSelection::Recipient,
                                coincident: StageCoincident::Exclude,
                                ticks: FADE_TICKS,
                            },
                            lease: None,
                        }),
                    ));
                }
            }
        }
        operations.extend(
            self.particles(context)
                .into_iter()
                .map(|operation| (None, operation)),
        );
        for (branch, operation) in operations {
            context.branch(branch, 0).start(operation)?;
        }
        Ok(Flow::until(age >= END_AGE && self.particles.is_empty()))
    }
}
