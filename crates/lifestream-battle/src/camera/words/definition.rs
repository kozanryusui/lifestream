//! Defines typed effect camera programs in scene units.
//!
//! Static effect definitions supply ordered eye and focus operations. Loading
//! checks finite coordinates and clocks before publishing the program. Runtime
//! captures the placement frame and executes the lanes at 15 Hz.

use super::motion::{Command, Motion};
use crate::effect::recipe::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Declares camera operations and their birth placement.
#[derive(Clone, Debug)]
pub struct CameraProgramSource {
    /// Definition-owned operations in execution order, ending with [`Command::End`].
    pub commands: &'static [Command],
    /// Definition-owned origin and optional coordinate frame sampled at birth.
    pub anchor: EffectAnchor,
    /// Definition-owned choice to follow the bound model point on fixed publication.
    pub follow: bool,
    /// Definition-owned maximum lifetime in battle frames, in `1..=4096`.
    pub ticks: u16,
}

/// Retains typed camera operations and placement through controller retirement.
#[derive(Clone, Debug)]
pub struct CameraProgramRecipe {
    /// Definition-owned commands in effect-local Bevy axes and world units, in execution order.
    pub(super) commands: Arc<[Command]>,
    /// Definition-owned origin and optional coordinate frame sampled at birth.
    pub anchor: EffectAnchor,
    /// Definition-owned choice to follow the bound model point throughout playback.
    pub follow: bool,
    /// Definition-owned maximum lifetime in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned view that replaces the lane publication over an age window; absence publishes the lanes.
    pub drift: Option<CameraDrift>,
}

/// Replaces a program's published view over an age window with offsets from the preceding eye.
///
/// On each camera age `a` in `start..start + ticks` the program publishes
/// `eye = E + R * eye_offset` and `focus = E + R * focus_offset`, where `E` is
/// the eye that the program published on age `a - 1` and `R` the frame
/// rotation. Consecutive ages therefore move the eye by `eye_offset` each age.
/// The lanes keep their clocks and motion under the drift, and the age after
/// the window publishes them again.
#[derive(Clone, Debug)]
pub struct CameraDrift {
    /// Definition-owned first camera age in battle frames; must be at least 1.
    pub start: u16,
    /// Definition-owned window length in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned eye offset from the preceding eye in frame-local Bevy axes and world units.
    pub eye: Vec3,
    /// Definition-owned focus offset from the preceding eye in frame-local Bevy axes and world units.
    pub focus: Vec3,
}

impl CameraProgramRecipe {
    /// Adds a drift window to the loaded program after checking its age window and offsets.
    pub fn drift(mut self, drift: CameraDrift) -> Result<Self> {
        ensure!(
            drift.start >= 1
                && (1..=4096).contains(&drift.ticks)
                && drift.eye.is_finite()
                && drift.focus.is_finite(),
            "camera drift window or offsets are invalid"
        );
        self.drift = Some(drift);
        Ok(self)
    }
}

impl CameraProgramSource {
    /// Checks coordinates, durations and terminal flow before camera playback.
    pub fn load(&self) -> Result<CameraProgramRecipe> {
        CameraProgramRecipe::new(
            self.commands.into(),
            self.anchor.clone(),
            self.follow,
            self.ticks,
        )
    }
}

impl CameraProgramRecipe {
    /// Checks coordinates, durations and terminal flow of commands that a definition builds at run time.
    ///
    /// Use it for programs whose coordinates depend on invocation state, such
    /// as random turns or actor sizes. The arguments have the meaning of the
    /// matching [`CameraProgramSource`] fields.
    pub fn new(
        commands: Arc<[Command]>,
        anchor: EffectAnchor,
        follow: bool,
        ticks: u16,
    ) -> Result<Self> {
        ensure!(
            (1..=4096).contains(&ticks),
            "camera program lifetime is invalid"
        );
        ensure!(
            !commands.is_empty()
                && commands.len() <= 4096
                && matches!(commands.last(), Some(Command::End)),
            "camera program requires a terminal operation within 4096 commands"
        );
        for command in commands.iter() {
            let motion = match command {
                Command::Lane { motion, .. } => motion,
                Command::Focal(length) => {
                    ensure!(*length <= 0x7fff, "camera focal length exceeds 0x7fff");
                    continue;
                }
                Command::Attach { .. } | Command::Detach(_) | Command::End => continue,
            };
            match motion {
                Motion::Set(position) => {
                    ensure!(position.is_finite(), "camera coordinate is non-finite")
                }
                Motion::Hold(ticks) | Motion::Yield(ticks) => {
                    ensure!(*ticks <= 4096, "camera hold exceeds 4096 ticks")
                }
                Motion::Linear { ticks, target }
                | Motion::Distance { ticks, target }
                | Motion::Accelerate { ticks, target }
                | Motion::Interpolate { ticks, target, .. } => {
                    ensure!(
                        (1..=4096).contains(ticks) && target.is_finite(),
                        "camera motion duration or destination is invalid"
                    );
                }
                Motion::Bend {
                    ticks,
                    target,
                    amplitude,
                    ..
                } => {
                    ensure!(
                        (1..=4096).contains(ticks) && target.is_finite() && amplitude.is_finite(),
                        "camera bend duration, destination or amplitude is invalid"
                    );
                }
            }
        }
        Ok(Self {
            commands,
            anchor,
            follow,
            ticks,
            drift: None,
        })
    }
}
