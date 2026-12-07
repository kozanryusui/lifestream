//! Shared field-command value types.

use std::f32::consts::{PI, TAU};

/// Rotation offset (3π/2) aligning FF7's raw-byte facing with Bevy's Z-axis
/// rotation. This is the same constant used by the host's `from_quat`.
const FF7_ROTATION_OFFSET: f32 = PI * 1.5;

/// Field rotation value using FF7's `0..=255` full-turn representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldRotation(u8);

impl FieldRotation {
    /// Builds a [`FieldRotation`] from a raw FF7 rotation byte.
    pub const fn from_raw(raw: u8) -> Self {
        Self(raw)
    }

    /// Returns the raw FF7 rotation byte (`0..=255`).
    pub const fn raw(&self) -> u8 {
        self.0
    }

    /// Computes a [`FieldRotation`] from a direction vector.
    ///
    /// The delta coordinates are in the host's coordinate system (Bevy),
    /// which is the same space used by the VM's entity positions (written
    /// back from Bevy transforms each frame).
    ///
    /// Returns `None` when the delta is zero (both positions are identical).
    pub fn from_delta(dx: i32, dy: i32) -> Option<Self> {
        if dx == 0 && dy == 0 {
            return None;
        }

        // Compute the Bevy-space angle, then convert to FF7's raw byte using
        // the same offset as `from_quat`: raw = (bevy_angle - 3π/2) * 256/TAU.
        let bevy_angle = (dy as f32).atan2(dx as f32);
        let raw = ((bevy_angle - FF7_ROTATION_OFFSET) * 256.0 / TAU).rem_euclid(256.0) as u8;
        Some(Self(raw))
    }

    /// Converts this FF7 rotation to radians.
    pub fn to_radians(&self) -> f32 {
        f32::from(self.0) * TAU / 256.0
    }
}
