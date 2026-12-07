//! Defines supported camera target automation and discontinuous yaw changes.
//!
//! Requests update scene-owned fixed state. Render interpolation cannot change
//! these targets, and flight framing follows the vehicle's physical phase.

use super::{WorldCamera, WorldCameraMode};
use lifestream_fixed::Angle;
use lifestream_formats::world::snapshot::SavedCamera;
use lifestream_vm_world::host::presentation::camera::CameraMode;
use std::f32::consts::TAU;

/// Lowest manual camera pitch in radians, converted from `0x480`.
pub(super) const MANUAL_PITCH_MIN: f32 = Angle::radians_from_units(1152.0);
/// Highest manual camera pitch in radians, converted from `0x780`.
pub(super) const MANUAL_PITCH_MAX: f32 = Angle::radians_from_units(1920.0);
/// Nearest manual camera distance in world units.
pub(super) const MANUAL_DISTANCE_MIN: f32 = 1000.0;
/// Farthest manual camera distance in world units.
pub(super) const MANUAL_DISTANCE_MAX: f32 = 15000.0;

/// Names the ground framing targets and their distinct units.
pub(super) struct CameraTargets {
    /// Target pitch in radians.
    pub pitch: f32,
    /// Target distance in world units.
    pub distance: f32,
    /// Vertical projection offset in logical pixels.
    pub projection_offset: f32,
}

impl WorldCameraMode {
    /// Converts a checked script mode to physical camera framing.
    pub(crate) fn from_script(mode: CameraMode) -> Self {
        match mode {
            CameraMode::Distant => Self::Distant,
            CameraMode::Fixed => Self::Fixed,
            CameraMode::Rotating => Self::Rotating,
            CameraMode::Flight => Self::Flight,
        }
    }

    /// Restores saved framing, returning a saved flight view to ground view.
    pub(crate) fn from_saved(saved: &SavedCamera) -> Self {
        match saved {
            SavedCamera::Distant | SavedCamera::Flight => Self::Distant,
            SavedCamera::Fixed => Self::Fixed,
            SavedCamera::Rotating => Self::Rotating,
        }
    }

    /// Returns the camera mode for a world save.
    pub fn to_saved(self) -> SavedCamera {
        match self {
            Self::Distant => SavedCamera::Distant,
            Self::Fixed => SavedCamera::Fixed,
            Self::Rotating => SavedCamera::Rotating,
            Self::Flight => SavedCamera::Flight,
        }
    }

    /// Encodes the physical camera mode for a script query.
    pub fn to_raw(self) -> u8 {
        match self {
            Self::Distant => 0,
            Self::Fixed => 1,
            Self::Rotating => 2,
            Self::Flight => 3,
        }
    }

    /// Returns the camera framing selected by this mode.
    pub(super) fn targets(&self) -> CameraTargets {
        match self {
            Self::Distant => CameraTargets {
                pitch: Angle::radians_from_units(1500.0),
                distance: 10000.0,
                projection_offset: 0.0,
            },
            Self::Fixed | Self::Rotating => CameraTargets {
                pitch: Angle::radians_from_units(1800.0),
                distance: 7000.0,
                projection_offset: 40.0,
            },
            Self::Flight => CameraTargets {
                pitch: Angle::radians_from_units(1800.0),
                distance: 4000.0,
                projection_offset: -30.0,
            },
        }
    }
}

/// Selects automatic framing or bounded manual pitch and distance control.
#[derive(Debug, Clone)]
pub(crate) enum CameraControl {
    /// Automation 0 follows ground-mode defaults while retaining yaw increments.
    Follow,
    /// Automation 2 freezes targets, smoothing, and height following.
    Frozen,
    /// Automation 1 advances authored pitch and distance targets each fixed tick.
    Manual {
        /// Target pitch in radians, clamped to the manual camera range.
        pitch: f32,
        /// Target distance in world units, clamped to 1000..=15000 on advancement.
        distance: f32,
        /// Signed pitch change in radians per fixed tick.
        pitch_step: f32,
        /// Signed distance change in world units per fixed tick.
        distance_step: f32,
    },
}

impl WorldCamera {
    /// Places an initialized scene at its script-selected ground framing.
    pub(crate) fn settle_initial_framing(&mut self) {
        let targets = self.mode.targets();
        match &self.control {
            CameraControl::Follow => {
                self.current.pitch = targets.pitch;
                self.current.distance = targets.distance;
            }
            CameraControl::Manual {
                pitch, distance, ..
            } => {
                self.current.pitch = *pitch;
                self.current.distance = *distance;
            }
            CameraControl::Frozen => {}
        }
        self.current.projection_offset = targets.projection_offset;
        self.previous = self.current.clone();
    }

    /// Selects bounded manual targets initialized from the current ground mode.
    pub fn manual(&mut self, pitch_step: f32, distance_step: f32) {
        let targets = self.mode.targets();
        self.control = CameraControl::Manual {
            pitch: targets.pitch,
            distance: targets.distance,
            pitch_step,
            distance_step,
        };
    }

    /// Changes yaw target and optionally discards interpolation through the previous yaw.
    pub(crate) fn yaw(&mut self, angle: f32, snap: bool) {
        self.target_yaw = angle.rem_euclid(TAU);
        if snap {
            self.current.yaw = self.target_yaw;
            self.previous.yaw = self.target_yaw;
        }
    }
}
