//! Applies phase-local rotation to finite mesh pose samples.
//!
//! Birth execution supplies a checked axis, bounded phases and unit-rotation
//! poses. Angle curves compose with the existing local rotation. Invalid angles
//! or mismatched sample counts abort the birth before presentation submission.

use crate::effect::recipe::RotationPath;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Composes phase rotations into mesh-local poses in fixed display order.
pub(crate) fn apply<'a>(
    path: &RotationPath,
    samples: impl Iterator<Item = &'a mut Transform>,
) -> Result<()> {
    let axis = path
        .axis
        .try_normalize()
        .context("effect rotation axis is degenerate")?;
    let mut samples = samples;
    for phase in path.phases {
        for age in 0..phase.ticks {
            let angle = phase.angle.sample(age);
            ensure!(angle.is_finite(), "effect rotation angle is non-finite");
            let sample = samples
                .next()
                .context("effect rotation exceeds its mesh clip")?;
            sample.rotation *= Quat::from_axis_angle(axis, angle);
        }
    }
    ensure!(
        samples.next().is_none(),
        "effect rotation ends before its mesh clip"
    );
    Ok(())
}
