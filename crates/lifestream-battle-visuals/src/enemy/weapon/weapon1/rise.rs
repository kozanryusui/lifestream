//! Defines enemy effect `0x96`: the ground bulges up and Ruby Weapon's tentacles rise.
//!
//! [`RiseOwner`] is the original's main callback. It simulates the smoke and
//! the tentacle children itself; the arena capture, the receiver meshes, the
//! word camera, the joint meshes, the actor writes and the shakes run as
//! engine operations.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the arena image. Starts the word camera. |
//! | 1 | Shakes the scene with amplitude 50 for 10 counters. Starts the two ring emitters. Plays sound `0x14c`. |
//! | 1..=10 | Each ring emitter births two smoke sprites per age around its center. |
//! | 11 | Starts the two receiver meshes. Shakes the scene with amplitude 20 for 28 counters, falling over 15. |
//! | 11..=38 | Births three smoke sprites per age from the receiver's moving vertices. |
//! | 39 | Starts the tentacle children. Plays sound `0x152`. |
//! | 84 | Selects formation camera pose 1; the owner retires. |
//!
//! # Arena capture
//!
//! The capture draws the arena's first mesh on black through the native view
//! `view = A * B * p + (0, 0, 3200)`, with `B` rows `(1, 0, -1)`, `(0, 1, 0)`,
//! `(1, 0, 1)` (Q12 `0x1000`) and `A` rows `(0x400, 0, 0)`, `(0, 0, -0x400)`,
//! `(0, 0x400, 0)`: view `(0.25 (x - z), -0.25 (x + z), 0.25 y + 3200)`, a
//! top-down look at the ground turned by 45 degrees. The original projects
//! with focal length `0x200` for a 240-row screen onto a 128x255 image
//! (high resolution; 64x128 otherwise) centered on the image, so the image
//! keeps the vertical field of view `2 * atan(120 / 512)` over 255 rows. The
//! 128x256 Lifestream image uses `2 * atan(128 / 544)` with the same focal
//! length of `127.5 * 512 / 120 = 544` pixels.
//!
//! # Receiver
//!
//! The receiver mesh has 341 vertices, 70 textured triangles and 300 textured
//! quads ([`FRONT`](super::data::FRONT), [`BACK`](super::data::BACK)). Both
//! copies draw on receiver ages `0..=72` (owner ages 11..=83) with the
//! captured image:
//!
//! - The back copy draws through native Euler `(0, -0x80, 0)`, scale
//!   `(1, 1, 0xd00 / 0x1000)` and translation `(1000, 0, 0)`, with its image
//!   rows reversed.
//! - The front copy is its mirror image across native X = 0: Euler
//!   `(0, 0x80, 0)`, the same scale with native X negated, translation
//!   `(-1000, 0, 0)`.
//!
//! On receiver age `c < 28` the pose moves toward target `k = c / 4` of
//! [`POSES`](super::data::POSES) (list `k + 1`; list 0 is the initial pose):
//! with `D = P[k] - P[k + 1]` per coordinate, the pose is
//! `P[k + 1] + (D * (0xc00 - (c % 4) * 0x400) >> 12)`, so it reaches each
//! target on `c % 4 == 3`. From age 28 it holds the last target. Faces mix
//! their gray toward `0x80` (the neutral texture modulation) by
//! `(0x1000 - c * 0x1000 / 28) / 0x1000` on ages below 28; triangles keep
//! gray `0x5f` afterward and quads `0x80` or more.
//!
//! Each receiver age below 28 makes three attempts to birth a smoke. An
//! attempt scans the vertices cyclically from a random index for the first
//! one with `D.y > 0` (moving up) and births a smoke at its current position
//! in the back copy's frame, with scale `0x1800 + (r & 0x7ff)`. The native X of
//! every other birth is negated, which places it on the front copy.
//!
//! # Tentacle children
//!
//! | Child age | Operations |
//! | --- | --- |
//! | 0 | Moves the tentacle to native Y 5000. Starts its 15 joint mesh draws. |
//! | 1..=14 | Raises the tentacle by native Y `0x14d` and births a smoke at its placement. |
//! | 14 | Shows the tentacle's own meshes and moves it to native Y 0. |
//!
//! # Word camera
//!
//! The program in world axes sets focus `(0, 0, -5000)` and eye
//! `(-15000, -5000, 3000)` and holds both for 10 ages. The focus then moves to
//! `(0, 0, 2500)` over 28 ages while the eye holds. Focus `(0, 0, 2500)` and
//! eye `(-1000, -4000, -3000)` are set, then over 45 ages the focus moves to
//! `(0, -3500, 2500)` and the eye to `(-1000, -4000, -5000)`. The original's
//! linear moves step by the truncated velocity `trunc(delta / ages)`, so the
//! targets below are the endpoints those steps reach.
//!
//! # Differences
//!
//! - The original captures the arena twice, once per polygon kind, with the
//!   same view; Lifestream captures once and both copies sample that image.
//! - The receiver inherits the blend and depth state of the preceding stage
//!   materials, which depends on the arena; Lifestream draws it opaque with
//!   depth testing (cannot be determined).
//! - The PC version accepts every receiver and joint mesh face without a
//!   facing test, as Lifestream does; the PlayStation version may cull back
//!   faces, which the PC executable does not show.

use super::{
    data::{BACK, FRONT, POSES},
    draw_smoke, ground, height, native, ring_smoke, shake, tentacle, tentacles, world_frame, Smoke,
    RING_CENTERS, SMOKE_ASSET, TENTACLE_ASSET, WORLD,
};
use crate::native::world;
use crate::random::rand15;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, ShapeSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorHeight, ActorSuppression, CameraCommand, CameraMotion, CameraProgramSource,
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor, EffectOperation,
        LockRelease, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, MeshTexture, SoundRecipe,
        StageSelection,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::MeshTable,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::rngs::SmallRng;

const SHAKE_SOUND: u16 = 0x14c;
const TENTACLE_SOUND: u16 = 0x152;

/// Declares the smoke bank, the joint meshes, both receiver copies and the dispatch entry.
pub(crate) static WEAPON1: EffectScript = EffectScript {
    name: "weapon1",
    assets: &[
        SMOKE_ASSET,
        TENTACLE_ASSET,
        receiver(FRONT_MESH, &FRONT),
        receiver(BACK_MESH, &BACK),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the initial owner state.
static TEMPLATE: RiseOwner = RiseOwner {
    tentacles: Vec::new(),
    smoke: Vec::new(),
    mirror: false,
};

/// Identifies the mirrored receiver copy.
const FRONT_MESH: MeshAssetId = MeshAssetId(0);

/// Identifies the receiver copy with reversed image rows.
const BACK_MESH: MeshAssetId = MeshAssetId(1);

/// Number of receiver vertices.
const VERTICES: usize = 341;

/// Receiver ages that move the pose: four per target, seven targets.
const MOVE_AGES: u32 = 28;

/// Receiver draws: ages 0..=72.
const RECEIVER_DRAWS: u32 = 73;

/// Owner age that starts the receiver.
const RECEIVER_AGE: u32 = 11;

/// Owner age that starts the tentacle children.
const TENTACLE_AGE: u32 = 39;

/// Owner age that ends the owner.
const RETIRE_AGE: u32 = 84;

/// Tentacle joint mesh draws: child ages 0..=14.
const TENTACLE_DRAWS: u16 = 15;

/// Last tentacle child age.
const RISE_LAST: u32 = 14;

/// Native tentacle height at child age 0.
const SUNK: i32 = 5000;

/// Native height step per tentacle update.
const RISE_STEP: i32 = 0x14d;

/// Image slot of the arena capture.
const CAPTURE_SLOT: CaptureSlot = CaptureSlot(0);

/// Declares a receiver copy that samples the capture through its texture coordinates.
const fn receiver(asset: MeshAssetId, table: &'static MeshTable) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset,
        mesh: LmdGeometry::Table(table),
        // Texture coordinates address the 128x256 capture image.
        uv_size: Some(UVec2::new(128, 256)),
        held_quads: 0,
        texture: None,
        shape: Some(ShapeSource::Computed(shapes)),
        scale: 1.0,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Returns the native receiver pose after the update of receiver age `age`.
fn pose(age: u32) -> [[i32; 3]; VERTICES] {
    let age = age.min(MOVE_AGES - 1) as usize;
    let target = age / 4 + 1;
    // Factor 0x1000 - ((age % 4) + 1) * 0x400.
    let factor = 0xc00 - (age % 4) as i32 * 0x400;
    let mut positions = [[0; 3]; VERTICES];
    for (vertex, position) in positions.iter_mut().enumerate() {
        for axis in 0..3 {
            let to = i32::from(POSES[target][vertex][axis]);
            let delta = i32::from(POSES[target - 1][vertex][axis]) - to;
            position[axis] = to + Q12(delta).mul(factor);
        }
    }
    positions
}

/// Builds the receiver shapes in Bevy mesh-local units: shape `c` is the pose of receiver age `c`.
fn shapes(_source: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
    Ok((0..MOVE_AGES)
        .map(|age| {
            pose(age)
                .iter()
                .map(|[x, y, z]| world(IVec3::new(*x, *y, *z)))
                .collect()
        })
        .collect())
}

/// Returns the back copy's transform; native `(1000, 0, 0)` is Bevy `(10, 0, 0)`.
fn back_transform() -> Transform {
    Transform {
        translation: Vec3::new(1000.0 * BATTLE_SCALE, 0.0, 0.0),
        rotation: euler_xyz(IVec3::new(0, -0x80, 0)),
        // Native scale 0xd00 / 0x1000 along Z.
        scale: Vec3::new(1.0, 1.0, Q12(0xd00).to_f32()),
    }
}

/// Builds a receiver copy's draws for receiver ages 0..=72.
fn receiver_mesh(mesh: MeshAssetId, front: bool) -> EffectOperation {
    let mut transform = back_transform();
    let mut linear = Mat3::IDENTITY;
    if front {
        // The front copy mirrors the back copy across native X = 0.
        transform.translation.x = -transform.translation.x;
        transform.rotation = euler_xyz(IVec3::new(0, 0x80, 0));
        linear = Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
    }
    let samples: Vec<_> = (0..RECEIVER_DRAWS)
        .map(|age| {
            let mix = if age < MOVE_AGES {
                Q12(0x1000 - Q12::ratio(age as i32, MOVE_AGES as i32).0).to_f32()
            } else {
                0.0
            };
            MeshSample {
                transform,
                linear,
                shape: age.min(MOVE_AGES - 1) as f32,
                // Gray 0x80 is the neutral texture modulation, display 1.
                display_mix: Vec4::new(1.0, 1.0, 1.0, mix),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        texture: MeshTexture::Capture(CAPTURE_SLOT),
        anchor: EffectAnchor::frame(WORLD, Vec3::ZERO).unshifted(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Captures the arena's first mesh from above for the receiver.
fn capture() -> CaptureRecipe {
    CaptureRecipe {
        slot: CAPTURE_SLOT,
        view: CaptureView::Native {
            anchor: EffectAnchor::frame(WORLD, Vec3::ZERO),
            // Columns are the view images of native X, Y and Z.
            matrix: Mat3::from_cols(
                Vec3::new(0.25, -0.25, 0.0),
                Vec3::new(0.0, 0.0, 0.25),
                Vec3::new(-0.25, -0.25, 0.0),
            ),
            translation: Vec3::new(0.0, 0.0, 3200.0),
            // 2 * atan(128 / 544) radians.
            fov: 0.462_22,
        },
        subject: CaptureSubject::Arena(0),
        key: false,
        size: UVec2::new(128, 256),
        ticks: 90,
    }
}

/// Defines the word camera in world axes: native `(x, y, z)` is Bevy `(x, -y, -z) * 0.01`.
///
/// Truncated steps: focus Z `-5000 + 267 * 28 = 2476`, focus Y `-77 * 45 = -3465`,
/// eye Z `-3000 - 44 * 45 = -4980`.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::frame(WORLD, Vec3::ZERO),
    follow: false,
    ticks: 84,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-150.0, 50.0, -30.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 28,
            target: Vec3::new(0.0, 0.0, -24.76),
        }),
        CameraCommand::eye(CameraMotion::Hold(28)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -25.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 40.0, 30.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 34.65, -25.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(-10.0, 40.0, 49.8),
        }),
        CameraCommand::End,
    ],
};

/// Holds a rising tentacle child.
#[derive(Clone, Copy, Debug)]
struct Rising {
    /// Original actor index.
    actor: u16,
    /// Native base height.
    height: i32,
    /// Native placement X/Z at child age 0.
    ground: IVec2,
}

/// Runs the rise owner, its emitters, receiver births, tentacle children and smoke.
#[derive(Clone, Debug)]
struct RiseOwner {
    /// Tentacle children started at age 39.
    tentacles: Vec<Rising>,
    /// Smoke children in creation order.
    smoke: Vec<Smoke>,
    /// Alternation latch: set negates the native X of the next receiver birth.
    mirror: bool,
}

impl RiseOwner {
    /// Makes the three receiver birth attempts of receiver age `age`.
    fn receiver_births(&mut self, age: u32, random: &mut SmallRng) {
        let phase = (age / 4) as usize;
        let positions = pose(age);
        let transform = back_transform();
        for _ in 0..3 {
            let start = (rand15(random) as usize) % VERTICES;
            // The delta current - target is positive in native Y for vertices that move up.
            let found = (0..VERTICES)
                .map(|offset| (start + offset) % VERTICES)
                .find(|vertex| POSES[phase][*vertex][1] > POSES[phase + 1][*vertex][1]);
            let Some(vertex) = found else {
                continue;
            };
            let [x, y, z] = positions[vertex];
            let local = world(IVec3::new(x, y, z));
            let mut point = native(transform.transform_point(local));
            if self.mirror {
                point.x = -point.x;
            }
            self.mirror = !self.mirror;
            let scale = (rand15(random) & 0x7ff) + 0x1800;
            self.smoke.push(Smoke {
                point,
                scale,
                age: 0,
            });
        }
    }
}

impl EffectBehavior for RiseOwner {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            0 => {
                operations.push(world_frame());
                // The battle lock ends when the owner retires.
                operations.push(EffectOperation::LockBattle(LockRelease::Ticks(
                    RETIRE_AGE as u16,
                )));
                operations.push(EffectOperation::WordCamera(CAMERA.load()?));
                operations.push(EffectOperation::CaptureImage(capture()));
            }
            1 => {
                operations.push(EffectOperation::Camera(shake(50, 10, 0)));
                operations.push(EffectOperation::sound(SoundRecipe::center(SHAKE_SOUND)));
            }
            RECEIVER_AGE => {
                operations.push(receiver_mesh(FRONT_MESH, true));
                operations.push(receiver_mesh(BACK_MESH, false));
                operations.push(EffectOperation::Camera(shake(20, 28, 15)));
            }
            TENTACLE_AGE => {
                operations.push(EffectOperation::sound(SoundRecipe::center(TENTACLE_SOUND)));
                self.tentacles = tentacles(context.formation)
                    .into_iter()
                    .map(|actor| Rising {
                        actor: actor.identity,
                        height: SUNK,
                        ground: ground(actor),
                    })
                    .collect();
            }
            _ => {}
        }
        if (1..=10).contains(&age) {
            for center in RING_CENTERS {
                // Each emitter adds 0x200 to the budget and births per full 0x100.
                for _ in 0..2 {
                    self.smoke
                        .push(ring_smoke(&mut context.random, center, 500, 0xfff));
                }
            }
        }
        if (RECEIVER_AGE..RECEIVER_AGE + MOVE_AGES).contains(&age) {
            self.receiver_births(age - RECEIVER_AGE, &mut context.random);
        }
        if age >= TENTACLE_AGE {
            let child = age - TENTACLE_AGE;
            for tentacle_child in &mut self.tentacles {
                let selection = StageSelection::Index(tentacle_child.actor);
                match child {
                    0 => {
                        operations.push(EffectOperation::LiftActors(ActorHeight {
                            selection,
                            height: height(SUNK),
                        }));
                        operations.push(tentacle(tentacle_child.actor, TENTACLE_DRAWS));
                    }
                    1..=RISE_LAST => {
                        // Native Y points down, so a smaller Y raises the tentacle.
                        tentacle_child.height -= RISE_STEP;
                        if child == RISE_LAST {
                            operations.push(EffectOperation::SuppressActors(ActorSuppression {
                                selection: selection.clone(),
                                suppressed: false,
                            }));
                            tentacle_child.height = 0;
                        }
                        operations.push(EffectOperation::LiftActors(ActorHeight {
                            selection,
                            height: height(tentacle_child.height),
                        }));
                        self.smoke.push(ring_smoke(
                            &mut context.random,
                            tentacle_child.ground,
                            300,
                            0x7ff,
                        ));
                    }
                    _ => {}
                }
            }
        }
        operations.extend(draw_smoke(&mut self.smoke));
        if age == RETIRE_AGE {
            operations.push(EffectOperation::FormationPose { index: 1 });
            for index in 0..context.recipients {
                context
                    .branch(Some(index), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        Ok(Flow::until(age >= RETIRE_AGE && self.smoke.is_empty()))
    }
}
