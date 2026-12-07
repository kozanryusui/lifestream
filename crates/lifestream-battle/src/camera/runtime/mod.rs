//! Executes scope-owned camera lanes on the battle fixed clock.
//!
//! Scene catalogs supply scripts; action bindings supply actors and targets.
//! Lane state owns instruction fetching and finite motion workers. Fixed
//! publication writes the scene rig and releases camera continuation on completion
//! or failure. A finished program moves to the battle root and holds its lanes
//! until another camera selection replaces it. Render processing consumes the
//! rig's interpolation endpoints.

mod advance;
mod binding;
mod lane;
mod motion;

pub(crate) use advance::advance;

use binding::CameraSubject;
use lane::LaneState;

use bevy::prelude::*;
use std::mem;

/// Selects the script source of a camera program.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CameraProgram {
    /// Action camera `index` of the scene camera bank.
    Action(u16),
    /// Executable preset scripts (camera id `-2`); the Fixed setting does not apply.
    Preset,
    /// Victory scripts of the camera bank (camera id `-3`); recipient selection does not apply.
    Victory,
}

/// Retains selected eye/focus lane execution until completion or cancellation.
///
/// A running program lives on its action scope or, for the opening, wave and
/// victory programs, on the battle root. A finished program lives on the root
/// with [`Self::held`] set until another camera selection removes it. Every
/// write of a root [`crate::camera::CameraContinuation::Preset`] or
/// [`crate::camera::CameraContinuation::Result`] also removes the root
/// runtime, so the new program starts fresh.
#[derive(Component)]
pub(crate) struct CameraRuntime {
    /// Scope-owned eye instructions and motion state in Bevy battle world units.
    pub(crate) eye: LaneState,
    /// Scope-owned focus instructions and motion state in Bevy battle world units.
    pub(crate) focus: LaneState,
    /// Camera-selected actor or target-center binding, retained until another selection.
    selected: CameraSubject,
    /// Scope-owned unpaused execution age in battle frames, bounded to 8192 until the program finishes.
    pub(crate) age: u16,
    /// Selection-owned script source of the program.
    camera: CameraProgram,
    /// Latches when the program finishes; the lanes then hold their coordinates and live tracking.
    held: bool,
}

impl CameraRuntime {
    /// Moves the lanes and subject into a held program and leaves terminal lanes behind.
    fn hold(&mut self) -> Self {
        Self {
            eye: self.eye.take(),
            focus: self.focus.take(),
            selected: mem::replace(&mut self.selected, CameraSubject::Targets),
            age: self.age,
            camera: self.camera.clone(),
            held: true,
        }
    }
}
