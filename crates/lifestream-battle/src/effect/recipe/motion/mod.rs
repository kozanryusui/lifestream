//! Defines finite travel phases between birth-captured effect anchors.
//!
//! Definitions own phase durations and movement rates. Execution samples both
//! anchors at birth and produces fixed poses for render interpolation. Each
//! phase resets its extra velocity; position carries across phase boundaries.

mod curve;
/// Supplies polynomial angle, distance and scale inputs.
pub use curve::ScalarCurve;
mod rotation;
/// Supplies finite local rotation phases.
pub use rotation::{RotationPath, RotationPhase};

use super::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Defines a finite path relative to its visual's captured birth position.
#[derive(Clone, Debug)]
pub struct MotionPath {
    /// Definition-owned destination sampled at birth to establish the travel vector.
    pub target: EffectAnchor,
    /// Definition-owned displacement from the birth anchor, in Bevy world units.
    pub offset: Vec3,
    /// Definition-owned facing policy applied before the visual's local rotation.
    pub facing: MotionFacing,
    /// Definition-owned phases totaling 1 through 4096 display ticks in execution order.
    pub phases: Cow<'static, [MotionPhase]>,
}

/// Defines movement applied after each displayed pose in a path phase.
#[derive(Clone, Debug)]
pub struct MotionPhase {
    /// Definition-owned duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned signed fraction of the captured source-to-target vector per tick.
    pub travel: f32,
    /// Definition-owned extra initial velocity in Bevy world units per second.
    pub velocity: Vec3,
    /// Definition-owned extra acceleration in Bevy world units per second squared.
    pub acceleration: Vec3,
}

/// Selects rotation that aligns a visual's local negative Z axis with movement.
#[derive(Clone, Copy, Debug)]
pub enum MotionFacing {
    /// Preserves the visual's declared rotation.
    Fixed,
    /// Faces the initial travel vector projected onto the movement space's XZ plane.
    Heading,
    /// Faces the current movement vector, including extra velocity.
    Tangent,
}

impl MotionPath {
    /// Checks phase operands and returns their duration in battle frames.
    pub(super) fn check(&self) -> Result<usize> {
        self.target.check()?;
        ensure!(
            self.offset.is_finite(),
            "effect motion offset is non-finite"
        );
        ensure!(
            !self.phases.is_empty() && self.phases.len() <= 4096,
            "effect motion requires 1..=4096 phases"
        );
        let mut duration = 0;
        for phase in self.phases.iter() {
            ensure!(
                (1..=4096).contains(&phase.ticks)
                    && phase.travel.is_finite()
                    && phase.velocity.is_finite()
                    && phase.acceleration.is_finite(),
                "effect motion phase is invalid"
            );
            duration += usize::from(phase.ticks);
        }
        ensure!(
            duration <= 4096,
            "effect motion duration exceeds 4096 ticks"
        );
        Ok(duration)
    }
}
