//! Samples finite phased paths into visual poses at birth.
//!
//! Invocation execution supplies captured world endpoints and local animation
//! samples. This module adds path translation and facing; visual controllers own
//! the resulting fixed poses and interpolate them at the render frame rate.

pub(crate) mod rotation;

use super::recipe::{MotionFacing, MotionPath};
use crate::catalog::BATTLE_RATE;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Applies movement phases to transform samples before visual submission.
///
/// Endpoints use Bevy world units. Each pose precedes its movement update at
/// `1 / 30` second intervals. Phase changes reset extra velocity and preserve
/// position. Degenerate facing vectors preserve the preceding rotation.
pub(super) fn apply<'a>(
    path: &MotionPath,
    source: Vec3,
    target: Vec3,
    mut samples: impl Iterator<Item = &'a mut Transform>,
) -> Result<()> {
    let travel = target - source;
    let mut position = path.offset;
    let mut facing = Quat::IDENTITY;
    for phase in path.phases.iter() {
        let mut velocity = phase.velocity;
        for _ in 0..phase.ticks {
            let step = travel * phase.travel + velocity / BATTLE_RATE;
            ensure!(
                position.is_finite() && step.is_finite(),
                "effect motion position or velocity is non-finite"
            );
            let direction = match path.facing {
                MotionFacing::Fixed => None,
                MotionFacing::Heading => Vec3::new(travel.x, 0.0, travel.z).try_normalize(),
                MotionFacing::Tangent => step.try_normalize(),
            };
            if let Some(direction) = direction {
                facing = Quat::from_rotation_arc(Vec3::NEG_Z, direction);
            }
            if let Some(sample) = samples.next() {
                sample.translation += position;
                sample.rotation = facing * sample.rotation;
                ensure!(
                    sample.translation.is_finite() && sample.rotation.is_finite(),
                    "effect motion pose is non-finite"
                );
            }
            // Position uses the current rate; acceleration changes the following tick's rate.
            position += step;
            velocity += phase.acceleration / BATTLE_RATE;
        }
    }
    Ok(())
}
