//! Defines Satan Slam of Chaos (Limit `0x45`) and its second stage (Limit `0x4e`).
//!
//! [`SatanSlam`] owns the whole sequence: the arena capture, the receiver that
//! raises the captured ground with the actors on it and breaks it apart, the
//! flash pair, the projectiles, the camera and the stage fade. It reveals the
//! first action's results, then releases the action while the sequence goes
//! on. The second action plays [`SatanSlamFinish`], which reveals its results
//! and ends on the signals that the sequence writes into the battle-scoped
//! effect control word. The actor streams own Chaos's motions.
//!
//! # Routes
//!
//! The second action strikes the recipients that survive the first. When
//! none survive, it targets Chaos alone and the receiver takes the
//! self-only route: it skips the raising and the projectiles and breaks the
//! flat ground apart instead. The first action's outcomes select the route.
//!
//! # Timeline
//!
//! Ages count owner updates from the start. The receiver starts at age 15;
//! [`receiver`] lists its phases.
//!
//! | Age (ordinary / self-only) | Operations |
//! | --- | --- |
//! | 0 | Sets the battle lock, captures the arena and starts the camera program. |
//! | 0..=15, 16..=31 | Stage fade 0, then `(age - 16) * 0x80` with black stage color; `0x800` until the ending. |
//! | 15..=183 / 15..=97 | Draws the receiver; sounds `0x14c`, `0x189`, `0x14b`, `0x1a5` and `0x152` on its events, all at the target-mask center. |
//! | 35 | Starts the flash pair. |
//! | 41 | Reveals the first action's results. |
//! | 52 | Releases the first action. |
//! | 84..=149 / none | Flies the projectiles. |
//! | 97 / none | Signals the second action's results. |
//! | 184..=191 / 98..=105 | Stage fade `0x800 - (age - 184) * 0x100` (self-only: from 98). |
//! | 192 / 106 | Cleanup: clears the fade, ends the camera, capture and lock, returns the actors and signals the end. |
//!
//! # Capture
//!
//! The capture renders the stage's first arena member through the
//! receiver-local view `(x / 23, -z / 28 - 5, 512 + y / 4096)`: straight down,
//! X compressed by 23 and Z by 28 per pixel, at view depth 512. The 192x256
//! image matches the receiver's texture coordinates, so each receiver vertex
//! samples the ground below it. At view depth 512 a view unit is a pixel, so
//! the 256-pixel image height spans `2 * atan(128 / 512)`.
//!
//! The receiver frame lies at the target-mask center on the ground and faces
//! native `-Z`, or `+Z` when the acting actor's native yaw is below `0x400`
//! or above `0xbff`.
//!
//! # Flash pair
//!
//! Two `FLASH_1` meshes face the camera at receiver-local `(±870, -1370,
//! -970)`. Their Q12 scale starts at 0, adds `0xe49` on the first four
//! updates and halves on the others; each moves `scale >> 3` native units
//! toward the camera. They draw ages 0..=12.
//!
//! # Camera
//!
//! The program places eye and focus in receiver-local native units:
//!
//! | Updates | Focus | Eye |
//! | --- | --- | --- |
//! | 0..45 | `(0, 0, 0)` linear toward `(0, 0, -1000)` over 50 | `(3000, -500, -7000)` with linked distance toward `(-6000, -12000, -6000)` over 45 |
//! | 45..75 | Linear toward `(0, 0, -1000)` over 30 | Linked distance toward `(10000, -4000, -3000)` over 30 |
//! | 75..125 | Linear toward `(0, 0, 0)` over 50 | Linear toward `(8000, -3000, -8000)` over 70 |
//! | 125..195 | Linear toward `(0, -3000, 0)` over 70 | Linear toward `(6000, -2000, -8000)` over 70 |
//! | 195.. | Holds | Holds |
//!
//! The cleanup ends it.
//!
//! # Action continuation
//!
//! The owner, the receiver, the camera and the stage fade run in the
//! original's actor callback pool and do not hold the first action. The flash
//! pair holds it until its last draw. The projectiles run in the primary pool
//! but start after the release; the second action has started by then and
//! ends on the cleanup signal after them, so they do not change when any
//! action continues; Lifestream starts them as detached parts.
//!
//! # Allowed differences
//!
//! - The breakup's turn and fall speeds come from a fixed random sequence;
//!   the original draws them per cast (allowed difference (a): randomness
//!   details).
//! - The original's second action selects the self-only route only when it
//!   starts before receiver phase 1 ends; Lifestream selects it from the first
//!   action's outcomes (allowed difference (c): the action queue starts the
//!   second action in time unless other work delays it).
//! - The breakup faces draw opaque on ages 0 to 4 and additive from age 5, so
//!   their fade to black reads as a fade-out. The original's semitransparent
//!   commands from age 5 inherit the blend of earlier draws (allowed
//!   difference (b)).
//! - The receiver's sampled heights stage the actors; cancellation returns
//!   them, and the self-only route returns them at the cleanup as well, where
//!   the original keeps the last height, which is the saved height after the
//!   lift falls to zero (allowed difference (b)).

mod data;
mod pursuit;
mod receiver;

use crate::enemy::frames::world_frame;
use crate::native::{native, word, world};
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, FramesSource, LmdGeometry, LmdSource, MeshSource, ShapeSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion, CameraProgramRecipe,
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, LockRelease, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, MeshTexture, SoundRecipe, SpriteAssetId, StageCoincident,
        StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe, StageSelection, StageShadow,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use std::{borrow::Cow, sync::Arc};

/// Declares the assets and the dispatch entry of the first stage.
pub(crate) static SATAN_SLAM: EffectScript = EffectScript {
    name: "satan_slam",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/limit2/satan/smoke_x.s",
            SpriteTextures::Single("ff7/data/battle/limit2/satan/smoke_x.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 400 precedes world-unit conversion.
            scale: 400.0,
            ..MeshSource::new(
                FLASH.0,
                "ff7/data/battle/limit2/satan/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                HEAD.0,
                "ff7/data/battle/limit2/satan/satan_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: RECEIVER,
            mesh: LmdGeometry::Table(&data::GROUND),
            uv_size: Some(CAPTURE_SIZE),
            held_quads: 0,
            texture: None,
            shape: Some(ShapeSource::Positions(&data::RAISED)),
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Frames(FramesSource {
            asset: BREAKUP,
            build: receiver::breakup_opaque,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Frames(FramesSource {
            asset: BREAKUP_FADING,
            build: receiver::breakup_fading,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares the dispatch entry of the second stage.
pub(crate) static SATAN_SLAM_FINISH: EffectScript = EffectScript {
    name: "satan_slam_finish",
    assets: &[],
    entries: &EffectScriptEntry::start(&SatanSlamFinish { revealed: false }),
};

/// Identifies the `SMOKE_X` bank.
const SMOKE: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `FLASH_1` mesh.
const FLASH: MeshAssetId = MeshAssetId(1);

/// Identifies the `SATAN_2` projectile mesh.
const HEAD: MeshAssetId = MeshAssetId(2);

/// Identifies the receiver mesh.
const RECEIVER: MeshAssetId = MeshAssetId(3);

/// Identifies the opaque breakup frames: faces of ages 0 to 4.
const BREAKUP: MeshAssetId = MeshAssetId(4);

/// Identifies the additive breakup frames: faces of ages 5 to 11, which fade to black.
const BREAKUP_FADING: MeshAssetId = MeshAssetId(5);

/// Defines the receiver frame slot.
const CENTER: usize = 1;

/// Defines the capture's image size in pixels.
const CAPTURE_SIZE: UVec2 = UVec2::new(192, 256);

/// Defines the owner age that starts the receiver.
const RECEIVER_AGE: u32 = 15;

/// Defines the owner age that reveals the first action's results.
const RESULT_AGE: u32 = 41;

/// Defines the owner age that signals the second action's results on the ordinary route.
const SECOND_AGE: u32 = 97;

/// Defines the updates between the ending and the cleanup.
const CLEANUP_DELAY: u32 = 8;

/// Defines the control-word bit that marks a running sequence.
const ACTIVE: u32 = 0x100;

/// Defines the control-word bit that signals the second action's results.
const SECOND: u32 = 0x200;

/// Defines the control-word bit that signals the cleanup, as the original's bit `0x80`.
const CLEANUP: u32 = 0x80;

/// Defines the latest owner age of the cleanup: the original's fallback ending 362 plus 8.
///
/// The second stage also stops waiting for the first stage's cleanup signal
/// at this age of its own and logs a warning; the original waits without a limit.
const FALLBACK_CLEANUP: u32 = 370;

/// Selects the receiver's route.
#[derive(Clone, Copy)]
pub(super) struct Route {
    /// Skips the raising and the projectiles when the second action strikes nobody.
    pub self_only: bool,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: SatanSlam = SatanSlam {
    route: Route { self_only: false },
    updates: Vec::new(),
    grid: None,
    facing: false,
    center: IVec3::ZERO,
    saved: Vec::new(),
    lifts: Vec::new(),
    projectiles: Vec::new(),
    emitter: None,
    cleanup: FALLBACK_CLEANUP,
};

/// Runs the first stage's whole sequence.
#[derive(Clone)]
struct SatanSlam {
    /// Receiver route.
    route: Route,
    /// Receiver updates from its birth.
    updates: Vec<receiver::Update>,
    /// Face grid for the actor heights; absent before age 0.
    grid: Option<receiver::Grid>,
    /// Faces native `+Z`.
    facing: bool,
    /// Native target-mask center at native Y 0.
    center: IVec3,
    /// Original actor indices and saved native heights of the formation actors.
    saved: Vec<(u16, i32)>,
    /// Native height offsets of the formation actors, in [`SatanSlam::saved`] order.
    lifts: Vec<i32>,
    /// Flying projectiles.
    projectiles: Vec<pursuit::Projectile>,
    /// Emitter age of the next update; absent before and after the emitter.
    emitter: Option<i32>,
    /// Owner age of the cleanup.
    cleanup: u32,
}

/// Returns a native receiver-local point as a Bevy offset in the receiver frame: `(x, -y, -z) * 0.01`.
fn local(x: i32, y: i32, z: i32) -> Vec3 {
    world(IVec3::new(x, y, z))
}

/// Returns an anchor at a receiver-local native point without a camera-ray offset.
fn at_center(point: Vec3) -> EffectAnchor {
    EffectAnchor::frame(CENTER, point).unshifted()
}

/// Returns the camera program in the receiver frame, ending at the cleanup.
fn camera(ticks: u32) -> Result<EffectOperation> {
    let commands = [
        CameraCommand::focus(CameraMotion::Set(local(0, 0, 0))),
        CameraCommand::eye(CameraMotion::Set(local(3000, -500, -7000))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: local(0, 0, -1000),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 45,
            target: local(-6000, -12000, -6000),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: local(0, 0, -1000),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 30,
            target: local(10000, -4000, -3000),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: local(0, 0, 0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 70,
            target: local(8000, -3000, -8000),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 70,
            target: local(0, -3000, 0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 70,
            target: local(6000, -2000, -8000),
        }),
        CameraCommand::focus(CameraMotion::Hold(1300)),
        CameraCommand::eye(CameraMotion::Hold(1300)),
        CameraCommand::End,
    ];
    Ok(EffectOperation::WordCamera(CameraProgramRecipe::new(
        Arc::new(commands),
        EffectAnchor::frame(CENTER, Vec3::ZERO),
        false,
        ticks as u16,
    )?))
}

/// Returns the arena capture through the receiver-local top view.
fn capture(ticks: u32) -> EffectOperation {
    EffectOperation::CaptureImage(CaptureRecipe {
        slot: CaptureSlot(0),
        view: CaptureView::Native {
            anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
            // Rows (1/23, 0, 0), (0, 0, -1/28) and (0, 1/4096, 0): Rx(0x400) after
            // the axis scales 0x1000/23, 1 and 0x1000/28 (Q12).
            matrix: Mat3::from_cols(
                Vec3::new(1.0 / 23.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, Q12(1).to_f32()),
                Vec3::new(0.0, -1.0 / 28.0, 0.0),
            ),
            translation: Vec3::new(0.0, -5.0, 512.0),
            // 2 * atan(128 / 512) radians.
            fov: 0.489_957,
        },
        subject: CaptureSubject::Arena(0),
        key: false,
        size: CAPTURE_SIZE,
        ticks: ticks as u16,
    })
}

/// Returns the flash pair: two camera-facing meshes at the receiver-local anchors.
fn pair() -> [EffectOperation; 2] {
    let mut scale: i32 = 0;
    let samples: Vec<MeshSample> = (0..13)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                radial: -((scale >> 3) as f32) * BATTLE_SCALE,
                ..MeshSample::IDENTITY
            };
            scale = if age < 4 { scale + 0xe49 } else { scale >> 1 };
            sample
        })
        .collect();
    let samples: Arc<[MeshSample]> = samples.into();
    [870, -870].map(|x| {
        EffectOperation::Mesh(MeshRecipe {
            mesh: FLASH,
            anchor: at_center(local(x, -1370, -970)),
            animation: MeshAnimation::Samples(samples.clone()),
            motion: Some(MeshMotion::Camera),
            ..MeshRecipe::DEFAULT
        })
    })
}

/// Returns the native yaw of a Bevy facing; Bevy `Ry(t)` is native yaw `-t`.
fn native_yaw(rotation: &Quat) -> i32 {
    let forward = *rotation * Vec3::Z;
    (Angle::units_from_radians(-forward.x.atan2(forward.z)).round() as i32).rem_euclid(0x1000)
}

impl SatanSlam {
    /// Prepares the route, the receiver and the actor heights and returns the start operations.
    fn start(&mut self, context: &mut EffectContext) -> Result<Vec<EffectOperation>> {
        self.route = Route {
            self_only: context.outcomes.iter().all(|outcome| outcome.killed),
        };
        self.facing = context.source.as_ref().is_some_and(|source| {
            let yaw = native_yaw(&source.rotation);
            !(0x400..=0xbff).contains(&yaw)
        });
        let origin = native(context.origin);
        self.center = IVec3::new(origin.x, 0, origin.z);
        self.updates = receiver::updates(&self.route);
        self.grid = Some(receiver::Grid::new());
        // The owner sees the receiver's ending on the update after it.
        let ending = RECEIVER_AGE + self.updates.len() as u32;
        self.cleanup = ending + CLEANUP_DELAY;
        self.saved = context
            .formation
            .iter()
            .map(|actor| (actor.identity, native(actor.placement).y))
            .collect();
        self.lifts = vec![0; self.saved.len()];
        let heading = if self.facing { -Vec3::Z } else { Vec3::Z };
        Ok(vec![
            world_frame(),
            EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CENTER),
                origin: EffectAnchor::INVOCATION,
                // The invocation lies at the target-mask center at native Y 0.
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(heading),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }),
            EffectOperation::ShareFlags {
                set: ACTIVE,
                clear: ACTIVE | SECOND | CLEANUP,
            },
            EffectOperation::LockBattle(LockRelease::Ticks(self.cleanup as u16)),
            EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp {
                            delay: 16,
                            rise_step: 0x80 << 16,
                            rise_frames: 16,
                            hold: 0x800,
                            fall_age: ending,
                            fall_from: 0x800 << 16,
                            fall_step: 0x100 << 16,
                        }
                        .weights(self.cleanup),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            },
            // The capture outlives the receiver; its cap is the cleanup.
            capture(self.cleanup + 1),
            camera(self.cleanup)?,
        ])
    }

    /// Returns the receiver's drawing operations that start at receiver update `index`.
    fn receiver_draws(&self, index: usize) -> Vec<EffectOperation> {
        let early: Vec<MeshSample> = self
            .updates
            .iter()
            .take_while(|update| !update.breakup)
            .map(|update| MeshSample {
                transform: Transform::from_scale(Vec3::new(1.0, Q12(update.scale).to_f32(), 1.0)),
                shape: Q12(update.morph).to_f32(),
                // Raw gray 128 mixes toward the face gray; raw 128 draws the image unchanged.
                display_mix: Vec4::new(1.0, 1.0, 1.0, 1.0 - Q12(update.gray).to_f32()),
                ..MeshSample::IDENTITY
            })
            .collect();
        let mut operations = Vec::new();
        if index == 0 && !early.is_empty() {
            operations.push(EffectOperation::Mesh(MeshRecipe {
                mesh: RECEIVER,
                texture: MeshTexture::Capture(CaptureSlot(0)),
                anchor: at_center(Vec3::ZERO),
                animation: MeshAnimation::Samples(early.into()),
                ..MeshRecipe::DEFAULT
            }));
        }
        let first = self.updates.iter().position(|update| update.breakup);
        if first == Some(index) {
            let count = self.updates.len() - index;
            // The self-only frames follow the ordinary route's frames.
            let offset = if self.route.self_only {
                receiver::breakup_frames(&receiver::updates(&Route { self_only: false }))
            } else {
                0
            };
            let samples: Vec<MeshSample> = (0..count)
                .map(|frame| MeshSample {
                    shape: (offset + frame) as f32,
                    ..MeshSample::IDENTITY
                })
                .collect();
            let samples: Arc<[MeshSample]> = samples.into();
            for mesh in [BREAKUP, BREAKUP_FADING] {
                operations.push(EffectOperation::Mesh(MeshRecipe {
                    mesh,
                    texture: MeshTexture::Capture(CaptureSlot(0)),
                    anchor: at_center(Vec3::ZERO),
                    animation: MeshAnimation::Samples(samples.clone()),
                    ..MeshRecipe::DEFAULT
                }));
            }
        }
        operations
    }

    /// Samples the actor heights on the receiver and returns their staging.
    fn lift(&mut self, context: &EffectContext, update: &receiver::Update) -> Vec<EffectOperation> {
        let Some(grid) = &self.grid else {
            return Vec::new();
        };
        let positions = receiver::positions(update.morph);
        let (low, high) = if self.facing {
            (-0xd58, 0xe70)
        } else {
            (-0xe70, 0xd58)
        };
        for ((identity, saved), lift) in self.saved.iter().zip(&mut self.lifts) {
            let Some(actor) = context
                .formation
                .iter()
                .find(|actor| actor.identity == *identity)
            else {
                continue;
            };
            let position = native(actor.placement);
            let offset = position - self.center;
            if offset.x.abs() > 0x888 || offset.z < low || offset.z > high {
                continue;
            }
            // The receiver lies in its own axes; facing +Z negates X and Z.
            let receiver_local = if self.facing {
                IVec2::new(-offset.x, -offset.z)
            } else {
                IVec2::new(offset.x, offset.z)
            };
            let Some(height) = grid.height(&positions, receiver_local, *saved) else {
                continue;
            };
            *lift = -word(Q12(height).mul(update.lift));
        }
        self.staging()
    }

    /// Stages every actor with a height offset for one update; the shadow hides while it is lifted.
    fn staging(&self) -> Vec<EffectOperation> {
        self.saved
            .iter()
            .zip(&self.lifts)
            .filter(|(_, lift)| **lift != 0)
            .map(|((identity, _), lift)| {
                EffectOperation::StageActors(StageRecipe {
                    selection: StageSelection::Index(*identity),
                    coincident: StageCoincident::Exclude,
                    anchor: EffectAnchor::INVOCATION,
                    origin: StageOrigin::Birth,
                    rotation: Quat::IDENTITY,
                    hinge: StageHinge::DEFAULT,
                    follow: StageFollow::Off,
                    phases: Cow::Owned(vec![StagePhase {
                        shift: world(IVec3::new(0, *lift, 0)),
                        shadow: StageShadow::Hidden,
                        ..StagePhase::HOLD
                    }]),
                })
            })
            .collect()
    }

    /// Advances the emitter and the projectiles and returns their draws.
    fn projectiles(&mut self) -> Vec<EffectOperation> {
        if let Some(age) = self.emitter {
            self.projectiles
                .extend(pursuit::launch(age, self.center, self.facing));
            // The emitter retires after its age 12.
            self.emitter = (age < 12).then_some(age + 1);
        }
        let mut operations = Vec::new();
        for projectile in &mut self.projectiles {
            operations.extend(projectile.update(HEAD, SMOKE));
        }
        self.projectiles.retain(|projectile| !projectile.done());
        operations
    }
}

impl EffectBehavior for SatanSlam {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.extend(self.start(context)?);
        }
        let mut release = false;
        // The flash pair runs in the original's primary pool and holds the
        // action; the owner, the receiver and their other children run in the
        // actor callback pool and do not.
        let mut held = Vec::new();
        if age >= RECEIVER_AGE {
            let index = (age - RECEIVER_AGE) as usize;
            operations.extend(self.receiver_draws(index));
            if let Some(update) = self.updates.get(index).cloned() {
                for event in &update.events {
                    match event {
                        receiver::Event::Sound(sound) => operations.push(EffectOperation::sound(
                            SoundRecipe::at(*sound, EffectAnchor::INVOCATION),
                        )),
                        receiver::Event::Pair => held.extend(pair()),
                        receiver::Event::Emitter => self.emitter = Some(0),
                        receiver::Event::Release => release = true,
                    }
                }
                operations.extend(self.lift(context, &update));
            } else if age < self.cleanup {
                // The last heights hold until the cleanup.
                operations.extend(self.staging());
            }
        }
        operations.extend(self.projectiles());
        if age == SECOND_AGE && !self.route.self_only {
            operations.push(EffectOperation::ShareFlags {
                set: SECOND,
                clear: 0,
            });
        }
        let cleanup = age >= self.cleanup;
        if cleanup {
            operations.push(EffectOperation::ShareFlags {
                set: CLEANUP,
                clear: ACTIVE,
            });
        }
        {
            let mut branch = context.branch(None, 0);
            branch.start_all(held)?;
            for operation in operations {
                branch.start(EffectOperation::detached(operation))?;
            }
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        Ok(if cleanup {
            Flow::Return
        } else if release {
            Flow::Release
        } else {
            Flow::Running
        })
    }
}

/// Reveals the second action's results on the sequence's signal and ends on its cleanup.
#[derive(Clone, Copy)]
struct SatanSlamFinish {
    /// Set after the results are revealed.
    revealed: bool,
}

impl EffectBehavior for SatanSlamFinish {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let flags = context.shared_flags;
        // A start without a running sequence, its cleanup or the fallback ending finishes the action.
        let finished = flags & CLEANUP != 0
            || flags & ACTIVE == 0
            || context.wait_expired(0, FALLBACK_CLEANUP, "the first stage's cleanup signal");
        let reveal = !self.revealed && (finished || flags & SECOND != 0);
        if reveal {
            self.revealed = true;
            // The self-only action targets Chaos, whose result shows no event.
            if context.source_only {
                for index in 0..context.recipients {
                    context
                        .branch(Some(index), 0)
                        .start(EffectOperation::ReleaseRecipient)?;
                }
            } else {
                context.reveal_recipients()?;
            }
        }
        Ok(Flow::until(finished))
    }
}
