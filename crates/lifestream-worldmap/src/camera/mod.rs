//! Owns ground and flight camera targets and fixed simulation snapshots.
//!
//! Input changes targets before script execution. Height follows the preceding
//! accepted actor position. Presentation interpolates snapshots without feedback.

mod control;
mod entry;
mod view;

pub(crate) use control::CameraControl;
pub(crate) use entry::{restore, WorldCameraSetup};

use crate::{angle, lifecycle::WorldEnterSystems, session::WorldSimulation, WorldPhase};
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Smoothing divisor for ground pitch, distance, and projection offset per fixed tick.
const TARGET_SMOOTHING: f32 = 4.0;
/// Smoothing divisor for ground yaw per fixed tick.
const YAW_SMOOTHING: f32 = 16.0;
/// World height difference above which ground following uses proportional smoothing.
const FOLLOW_SMOOTH_THRESHOLD: f32 = 200.0;
/// Divisor for proportional ground-height following per fixed tick.
const FOLLOW_SMOOTHING: f32 = 8.0;
/// Maximum direct ground-height correction in world units per fixed tick.
const FOLLOW_DIRECT_STEP: f32 = 50.0;

/// Registers the scene camera when world gameplay starts.
pub(super) struct WorldCameraPlugin;

impl Plugin for WorldCameraPlugin {
    /// Registers camera display creation for accepted world scenes.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Ready),
            spawn_scene.in_set(WorldEnterSystems::Camera),
        );
    }
}

/// Creates the accepted world's physical camera after scene resources enter the ECS.
fn spawn_scene(mut commands: Commands, mut simulation: ResMut<WorldSimulation>) {
    let camera = entry::prepare(&mut simulation);
    entry::spawn(&mut commands, &camera);
    commands.insert_resource(camera);
}

/// Selects world framing and movement-axis behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum WorldCameraMode {
    /// Mode 0 uses fixed world axes and a distant, higher viewpoint.
    Distant,
    /// Mode 1 uses fixed axes with the closer framing.
    Fixed,
    /// Mode 2 rotates input by target camera yaw.
    #[default]
    Rotating,
    /// Mode 3 follows an airborne vehicle with flight framing.
    Flight,
}

/// Stores a physical ground-camera sample in world units and radians.
#[derive(Debug, Clone)]
pub(crate) struct CameraPose {
    /// Yaw in radians.
    pub yaw: f32,
    /// Pitch in radians.
    pub pitch: f32,
    /// Distance from the followed ground point in world units.
    pub distance: f32,
    /// Simulation-owned vertical projection offset from viewport center, in logical pixels.
    pub projection_offset: f32,
    /// Followed world Y height from the preceding accepted actor position.
    pub height: f32,
    /// Signed camera bank in radians during flight.
    pub bank: f32,
    /// Flight framing blend in 0..=1, owned by the vehicle transition.
    pub flight_blend: f32,
}

/// Retains fixed camera state until its scene is removed.
#[derive(Debug, Clone)]
pub(crate) struct WorldCamera {
    /// Simulation-owned ground mode, authoritative until changed.
    pub mode: WorldCameraMode,
    /// Mode whose pitch and distance targets replace those of [`Self::mode`];
    /// a landing back to [`WorldCameraMode::Distant`] sets it until the
    /// landing ends.
    pub framing: Option<WorldCameraMode>,
    /// Current target yaw in radians.
    pub target_yaw: f32,
    /// Signed yaw increment in radians per fixed tick.
    pub yaw_step: f32,
    /// Automatic framing or explicitly controlled pitch and distance targets.
    pub control: CameraControl,
    /// Current fixed camera sample.
    pub current: CameraPose,
    /// Previous fixed sample retained for render interpolation.
    pub previous: CameraPose,
    /// Fixed projection shake in logical viewport pixels; physical view remains unshaken.
    pub shake: Vec2,
}

impl WorldCamera {
    /// Initializes the selected ground framing without an interpolation jump.
    /// The followed height is world Y in world units.
    pub fn new(height: f32, mode: WorldCameraMode) -> Self {
        let targets = mode.targets();
        let current = CameraPose {
            yaw: 0.0,
            pitch: targets.pitch,
            distance: targets.distance,
            projection_offset: targets.projection_offset,
            height,
            bank: 0.0,
            flight_blend: 0.0,
        };
        Self {
            mode,
            framing: None,
            target_yaw: 0.0,
            yaw_step: 0.0,
            control: CameraControl::Follow,
            previous: current.clone(),
            current,
            shake: Vec2::ZERO,
        }
    }

    /// Follows previous ground height during the camera-height phase.
    pub fn follow(&mut self, height: f32, moved: bool) {
        if matches!(self.control, CameraControl::Frozen) {
            return;
        }
        let delta = height - self.current.height;
        self.current.height += if moved || delta.abs() > FOLLOW_SMOOTH_THRESHOLD {
            delta / FOLLOW_SMOOTHING
        } else {
            delta.clamp(-FOLLOW_DIRECT_STEP, FOLLOW_DIRECT_STEP)
        };
    }

    /// Advances ground targets once per nominal 30 Hz camera-control phase.
    ///
    /// The flight transition sets the vertical projection offset directly, so
    /// it does not ease toward its target in [`WorldCameraMode::Flight`].
    pub fn advance(&mut self) {
        let targets = self.framing.as_ref().unwrap_or(&self.mode).targets();
        let (pitch, distance) = (targets.pitch, targets.distance);
        let (pitch, distance) = match &mut self.control {
            CameraControl::Follow => (pitch, distance),
            CameraControl::Frozen => return,
            CameraControl::Manual {
                pitch,
                distance,
                pitch_step,
                distance_step,
            } => {
                *pitch = (*pitch + *pitch_step)
                    .clamp(control::MANUAL_PITCH_MIN, control::MANUAL_PITCH_MAX);
                *distance = (*distance + *distance_step)
                    .clamp(control::MANUAL_DISTANCE_MIN, control::MANUAL_DISTANCE_MAX);
                (*pitch, *distance)
            }
        };
        self.target_yaw = (self.target_yaw + self.yaw_step).rem_euclid(TAU);
        self.current.pitch += (pitch - self.current.pitch) / TARGET_SMOOTHING;
        self.current.distance += (distance - self.current.distance) / TARGET_SMOOTHING;
        if self.mode != WorldCameraMode::Flight {
            self.current.projection_offset +=
                (targets.projection_offset - self.current.projection_offset) / TARGET_SMOOTHING;
        }
        self.current.yaw = (self.current.yaw
            + angle::delta(self.current.yaw, self.target_yaw) / YAW_SMOOTHING)
            .rem_euclid(TAU);
    }
}
