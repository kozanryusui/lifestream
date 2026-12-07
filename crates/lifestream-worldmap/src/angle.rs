//! Converts world script angles at the engine boundary.
//!
//! World simulation uses radians. Script commands, persistent records, and
//! authored angular changes use `0x1000` units per turn at their input boundaries.

use std::f32::consts::TAU;

/// Native angle units in a complete revolution.
const NATIVE_TURN: f32 = 4096.0;

/// Converts a native world angle to radians.
pub(crate) fn from_native(angle: f32) -> f32 {
    angle * TAU / NATIVE_TURN
}

/// Encodes a normalized radian angle for scripts and persistent state.
pub(crate) fn to_native(angle: f32) -> u16 {
    ((angle.rem_euclid(TAU) * NATIVE_TURN / TAU).round() as i32).rem_euclid(4096) as u16
}

/// Returns the shortest signed radian turn from one facing to another.
pub fn delta(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI
}
