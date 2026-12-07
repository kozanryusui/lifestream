//! Defines phase-local rotation around a mesh's local axis.
//!
//! Static definitions own an axis and angle curves. Loading checks finite
//! durations and numeric inputs. Birth execution composes sampled rotations
//! with the clip's existing local pose before render interpolation.

use super::ScalarCurve;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Supplies finite angle phases around a local rotation axis.
#[derive(Clone, Copy, Debug)]
pub struct RotationPath {
    /// Definition-owned unit rotation axis in mesh-local Bevy axes.
    pub axis: Vec3,
    /// Definition-owned phases totaling `1..=4096` ticks in execution order.
    pub phases: &'static [RotationPhase],
}

/// Supplies a phase-local angle curve over a fixed duration.
#[derive(Clone, Debug)]
pub struct RotationPhase {
    /// Definition-owned duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned angle in radians, evaluated from phase-local tick age.
    pub angle: ScalarCurve,
}

impl RotationPath {
    /// Checks phase bounds and unit-axis inputs and returns duration in battle frames.
    pub(in crate::effect::recipe) fn check(&self) -> Result<usize> {
        ensure!(
            self.axis.is_finite() && (self.axis.length_squared() - 1.0).abs() < 0.001,
            "effect rotation axis is invalid"
        );
        ensure!(
            !self.phases.is_empty() && self.phases.len() <= 4096,
            "effect rotation phase count is invalid"
        );
        let mut ticks = 0_usize;
        for phase in self.phases {
            ensure!(
                (1..=4096).contains(&phase.ticks),
                "effect rotation phase duration is invalid"
            );
            ensure!(
                phase.angle.start.is_finite()
                    && phase.angle.linear.is_finite()
                    && phase.angle.quadratic.is_finite(),
                "effect rotation curve is non-finite"
            );
            ticks += usize::from(phase.ticks);
        }
        ensure!(ticks <= 4096, "effect rotation exceeds 4096 ticks");
        Ok(ticks)
    }
}
