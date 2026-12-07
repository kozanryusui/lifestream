//! Owns fixed action camera execution, actor gates and smooth view publication.
//!
//! Action selection retains the camera request on its scope. Actor motion can
//! close the instruction gate, and a later actor request opens it. Camera execution
//! advances selected eye/focus lanes and releases continuation when finite work
//! finishes or fails. A finished program keeps its view until another camera
//! selection replaces it or, for action cameras, until the action retires.
//! Render cameras consume the scene rig's interpolation samples.

use bevy::prelude::*;

pub(crate) mod actor;
pub(crate) mod frame;
pub(crate) mod modifier;
pub(crate) mod present;
pub(crate) mod presets;
pub(crate) mod runtime;
pub(crate) mod scene;
pub(crate) mod words;

/// Selects camera id `-4`: the action keeps the previous action's camera program and view.
pub(crate) const PREVIOUS_CAMERA: u16 = 0xfffc;

/// Retains the selected camera's continuation throughout an action scope.
#[derive(Component, Debug)]
pub(crate) enum CameraContinuation {
    /// Runs no action camera program.
    ///
    /// An action that starts with this value selects camera id `-1`: its
    /// selection stops held programs and the view blends toward the formation pose.
    KeepCurrent,
    /// Keeps the previous action's held program (camera id `-4`).
    ///
    /// Camera execution replaces it with [`Self::KeepCurrent`] on the first tick of the action.
    Previous,
    /// Runs the selected camera program while the action is active.
    ///
    /// Action retirement does not wait for it: a program that is still running
    /// when the action retires stops where it is, and the next action's camera
    /// selection takes over the view.
    Selected {
        /// Definition-selected camera identity in the battle camera table.
        camera: u16,
    },
    /// Runs the selected preset camera program while the action is active, like [`Self::Selected`].
    Preset {
        /// Preset index from 0 through 102 in the executable preset table.
        selector: u8,
    },
    /// Runs the camera bank's victory scripts (camera id `-3`) on the scene root.
    Result {
        /// Script lane from 0 through 2.
        lane: u8,
    },
}

/// Owns the actor-controlled gate observed by camera execution.
///
/// Action selection opens this gate. Actor motion closes it before publication;
/// an explicit release opens it. The latch remains authoritative until scope
/// cancellation or retirement. It does not signal camera-program completion.
#[derive(Component, Debug, Default)]
pub(crate) struct CameraGate {
    /// Actor-owned latch that holds camera instructions while true.
    pub held: bool,
}

impl CameraContinuation {
    /// Retains a requested camera, the previous camera for [`PREVIOUS_CAMERA`], or camera id `-1` for `None`.
    pub fn new(camera: Option<u16>) -> Self {
        match camera {
            Some(PREVIOUS_CAMERA) => Self::Previous,
            Some(camera) => Self::Selected { camera },
            None => Self::KeepCurrent,
        }
    }
}
