//! Supplies birth-sampled quad orientation to camera presentation.
//!
//! Birth captures the basis, frame rotation and Euler motion on the sequence
//! controller. Presentation reads it every render with the interpolated display
//! age and the rendered camera. Sequence ownership bounds its lifetime.

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Selects how a resolved Euler turn composes with the camera.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FacingBasis {
    /// Composes the Euler turn after the camera rotation.
    View,
    /// Composes the Euler turn after the birth frame rotation; the quad is a world sheet.
    World,
    /// Keeps the frame and Euler image of local +Y as up and turns the quad about it toward the camera.
    Axis,
}

/// Holds a sprite sequence's birth-selected quad orientation.
#[derive(Component, Clone)]
pub(crate) struct SpriteFacing {
    /// Birth-selected composition with the camera, authoritative until sequence retirement.
    pub basis: FacingBasis,
    /// Birth-captured finite unit world rotation of the basis; unused by [`FacingBasis::View`].
    pub frame: Quat,
    /// Birth-sampled Euler angles in radians around Bevy X, Y and Z at display age zero.
    pub angles: Vec3,
    /// Birth-sampled angle change in radians per 15 Hz display frame.
    pub rates: Vec3,
    /// Birth-captured Euler angles in radians per 15 Hz display frame that replace `angles` and `rates`.
    ///
    /// Ages between frames interpolate; ages past the last frame hold it.
    pub track: Option<Arc<[Vec3]>>,
}

impl SpriteFacing {
    /// Resolves the quad's world rotation at a display age from the rendered camera's unit quaternion.
    ///
    /// `age` counts 15 Hz display frames and can be fractional between fixed updates.
    pub(super) fn rotation(&self, camera: Quat, age: f32) -> Result<Quat> {
        let angles = match &self.track {
            Some(track) => {
                let last = track.len().saturating_sub(1);
                let index = (age.max(0.0).floor() as usize).min(last);
                let from = track.get(index).context("sprite facing track is empty")?;
                let to = track.get((index + 1).min(last)).unwrap_or(from);
                from.lerp(*to, (age - index as f32).clamp(0.0, 1.0))
            }
            None => self.angles + self.rates * age,
        };
        let turn = Quat::from_euler(EulerRot::YXZ, angles.y, angles.x, angles.z);
        match self.basis {
            FacingBasis::View => Ok(camera * turn),
            FacingBasis::World => Ok(self.frame * turn),
            FacingBasis::Axis => {
                let up = (camera.inverse() * (self.frame * turn * Vec3::Y))
                    .try_normalize()
                    .context("sprite facing up direction is invalid")?;
                // The right axis stays in the camera plane, so the quad turns about `up` toward the viewer.
                let right = Vec3::new(up.y, -up.x, 0.0)
                    .try_normalize()
                    .context("sprite facing up direction is parallel to view")?;
                let normal = right.cross(up);
                Ok(camera * Quat::from_mat3(&Mat3::from_cols(right, up, normal)))
            }
        }
    }
}
