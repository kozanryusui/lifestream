//! Provides the fixed-point angles, vectors and rotations of the ride.
//!
//! Angles use `0x1000` units per turn. Vectors use PSX world units with Y
//! pointing down. The ride module computes these values through the FPU and
//! truncates toward zero; the helpers do the same.

use bevy::math::{Mat3, Vec3};
use std::f64::consts::TAU;

/// Angle units per full turn.
pub(crate) const FULL_TURN: i32 = 0x1000;

/// Returns the model rotation `Ry * Rx * Rz` of three angles in PSX axes
/// for column vectors: Z turns first, then X, then Y.
///
/// A positive X angle of `0x400` turns `+Z` to `-Y`.
pub(crate) fn rotation(angles: [i32; 3]) -> Mat3 {
    let [rx, ry, rz] = axis_rotations(angles);
    ry * rx * rz
}

/// Returns the effect rotation `Rz * Rx * Ry` of three angles for column
/// vectors: Y turns first, then X, then Z.
///
/// The ride builds it in row-vector mode, where the effect transform
/// applies the Y angle before the X angle.
pub(crate) fn effect_rotation(angles: [i32; 3]) -> Mat3 {
    let [rx, ry, rz] = axis_rotations(angles);
    rz * rx * ry
}

/// Returns the X, Y and Z axis rotations of three angles.
fn axis_rotations(angles: [i32; 3]) -> [Mat3; 3] {
    let [x, y, z] = angles.map(|angle| (f64::from(angle) * TAU / f64::from(FULL_TURN)) as f32);
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    // Columns of the column-vector matrices.
    let rx = Mat3::from_cols(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, cx, sx),
        Vec3::new(0.0, -sx, cx),
    );
    let ry = Mat3::from_cols(
        Vec3::new(cy, 0.0, -sy),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(sy, 0.0, cy),
    );
    let rz = Mat3::from_cols(
        Vec3::new(cz, sz, 0.0),
        Vec3::new(-sz, cz, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );
    [rx, ry, rz]
}
