//! Provides the fixed-point math of the submarine simulation.
//!
//! Angles use `0x1000` units per turn. Vectors use world axes with Y
//! pointing down. Trigonometry, rotations and cross products run through
//! floats and truncate toward zero; square roots and normalisation use the
//! table method of [`SQRT_TABLE`] and [`RSQRT_TABLE`].

use crate::data::{RSQRT_TABLE, SQRT_TABLE};
use lifestream_fixed::{Angle, Trig, Q12};

use std::mem;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::DegreesF64Trunc;

/// Holds a Q12 rotation matrix in row-major order.
pub(crate) type Matrix = [i16; 9];

/// Identity matrix.
pub(crate) const IDENTITY: Matrix = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000];

/// Returns the angle of the direction `(x, z)` in units, `0` along `+z`.
///
/// The function folds the direction into the first octant, so the result
/// lies in `-0x800..=0x800`; `(0, 0)` gives `0`.
pub(crate) fn heading(x: i32, z: i32) -> i32 {
    let (mut small, mut large) = (x.wrapping_abs(), z.wrapping_abs());
    let mut angle = if large == 0 {
        if small == 0 {
            return 0;
        }
        0x400
    } else {
        let swapped = large <= small;
        if swapped {
            mem::swap(&mut small, &mut large);
        }
        let angle = Angle::atan2_degrees_folded(small, large).0;
        if swapped {
            0x400 - angle
        } else {
            angle
        }
    };
    if z < 0 {
        angle = 0x800 - angle;
    }
    if x < 0 {
        angle = -angle;
    }
    angle
}

/// Returns the number of leading sign bits: leading zeros of a positive
/// value, leading ones of zero or a negative value.
fn leading_bits(value: i32) -> i32 {
    if value < 1 {
        value.leading_ones() as i32
    } else {
        value.leading_zeros() as i32
    }
}

/// Returns the table index and the shift of a squared length.
fn normalise(value: i32) -> (usize, u32) {
    let bits = leading_bits(value);
    let even = (bits >> 1) * 2;
    let mut index = value;
    if even == 32 {
        index = 0;
    }
    if even < 24 {
        index >>= 24 - even;
    } else {
        index = index.wrapping_shl((even - 24) as u32);
    }
    // `(31 - even) / 2` truncates toward zero.
    let shift = ((31 - even) / 2) as u32 & 31;
    (usize::try_from(index).unwrap_or(0), shift)
}

/// Returns the square root of a squared length in whole units.
pub(crate) fn sqrt(value: i32) -> i32 {
    let (index, shift) = normalise(value);
    let root = SQRT_TABLE.get(index).copied().unwrap_or(0);
    Q12(i32::from(root) << shift).floor()
}

/// Normalises a vector to Q12 length and returns its whole-unit length.
pub(crate) fn normalize(vector: &mut [i32; 3]) -> i32 {
    let squared = vector.iter().fold(0i32, |sum, value| {
        sum.wrapping_add(value.wrapping_mul(*value))
    });
    let (index, shift) = normalise(squared);
    let factor = RSQRT_TABLE.get(index).copied().map_or(0, i32::from);
    for value in vector.iter_mut() {
        *value = value.wrapping_mul(factor) >> shift;
    }
    let root = SQRT_TABLE.get(index).copied().unwrap_or(0);
    Q12(i32::from(root) << shift).floor()
}

/// Returns the unit direction of a vector in Q12 and its whole-unit length.
pub(crate) fn direction(vector: [i32; 3]) -> ([i32; 3], i32) {
    let mut unit = vector;
    let length = normalize(&mut unit);
    (unit, length)
}

/// Returns `matrix * vector`, each row truncated toward zero.
pub(crate) fn rotate(matrix: &Matrix, vector: [i32; 3]) -> [i32; 3] {
    let value = vector.map(|value| value as f32);
    let row = |row: usize| {
        let base = row * 3;
        let sum = Q12(i32::from(matrix[base])).to_f32() * value[0]
            + Q12(i32::from(matrix[base + 1])).to_f32() * value[1]
            + Q12(i32::from(matrix[base + 2])).to_f32() * value[2];
        sum as i32
    };
    [row(0), row(1), row(2)]
}

/// Returns the Q12 product `left * right` of two matrices.
pub(crate) fn multiply(left: &Matrix, right: &Matrix) -> Matrix {
    let mut out = [0i16; 9];
    for column in 0..3 {
        let vector = [
            i32::from(right[column]),
            i32::from(right[3 + column]),
            i32::from(right[6 + column]),
        ];
        let product = rotate(left, vector);
        for row in 0..3 {
            out[row * 3 + column] = product[row] as i16;
        }
    }
    out
}

/// Returns the rotation about X: `[1 0 0; 0 c -s; 0 s c]`.
pub(crate) fn rotation_x(angle: i32) -> Matrix {
    let (s, c) = (
        TRIG.sin(Angle(angle)).0 as i16,
        TRIG.cos(Angle(angle)).0 as i16,
    );
    [0x1000, 0, 0, 0, c, -s, 0, s, c]
}

/// Returns the rotation about Y: `[c 0 s; 0 1 0; -s 0 c]`.
pub(crate) fn rotation_y(angle: i32) -> Matrix {
    let (s, c) = (
        TRIG.sin(Angle(angle)).0 as i16,
        TRIG.cos(Angle(angle)).0 as i16,
    );
    [c, 0, s, 0, 0x1000, 0, -s, 0, c]
}

/// Returns the rotation about Z: `[c -s 0; s c 0; 0 0 1]`.
pub(crate) fn rotation_z(angle: i32) -> Matrix {
    let (s, c) = (
        TRIG.sin(Angle(angle)).0 as i16,
        TRIG.cos(Angle(angle)).0 as i16,
    );
    [c, -s, 0, s, c, 0, 0, 0, 0x1000]
}

/// Returns the forward axis of pitch and yaw: `(cos p * sin y, -sin p, cos p * cos y)`.
pub(crate) fn forward(pitch: i32, yaw: i32) -> [i32; 3] {
    let (sp, cp) = (TRIG.sin(Angle(pitch)), TRIG.cos(Angle(pitch)));
    let (sy, cy) = (TRIG.sin(Angle(yaw)), TRIG.cos(Angle(yaw)));
    [
        i32::from(Q12(cp.0 as i16 as i32).mul(sy.0 as i16 as i32) as i16),
        i32::from(-(sp.0 as i16)),
        i32::from(Q12(cp.0 as i16 as i32).mul(cy.0 as i16 as i32) as i16),
    ]
}

/// Returns the right, up and forward axes of a body turned by
/// `Ry(yaw) * Rx(pitch) * Rz(roll)`.
///
/// Each angle is wrapped into `0..0x1000` first.
pub(crate) fn body_axes(angles: [i16; 3]) -> [[i32; 3]; 3] {
    let wrap = |angle: i16| (i32::from(angle) + 0x1000) & 0xfff;
    let pitch = rotation_x(wrap(angles[0]));
    let roll = rotation_z(wrap(angles[2]));
    let yaw = rotation_y(wrap(angles[1]));
    let body = multiply(&yaw, &multiply(&pitch, &roll));
    let column = |index: usize| {
        [
            i32::from(body[index] as i16),
            i32::from(body[3 + index] as i16),
            i32::from(body[6 + index] as i16),
        ]
    };
    [column(0), column(1), column(2)]
}

/// Returns the model matrix `Ry(yaw) * Rz(roll) * Rx(pitch)` of an object.
pub(crate) fn model_matrix(angles: [i16; 3]) -> Matrix {
    let pitch = rotation_x(i32::from(angles[0]));
    let roll = rotation_z(i32::from(angles[2]));
    let yaw = rotation_y(i32::from(angles[1]));
    multiply(&yaw, &multiply(&roll, &pitch))
}

/// Returns the map column and row of a Q12 position, unclamped.
///
/// `column = (x + 0x800) / 64` and `row = (0x800 - z) / 64` in world units,
/// both truncated toward zero.
pub(crate) fn cell_of(x: i32, z: i32) -> (i32, i32) {
    ((Q12(x).floor() + 0x800) / 64, (0x800 - Q12(z).floor()) / 64)
}

/// Returns the map cell index of a Q12 position, clamped to the map.
pub(crate) fn cell_index(x: i32, z: i32) -> usize {
    let (column, row) = cell_of(x, z);
    (row.clamp(0, 0x3f) * 0x40 + column.clamp(0, 0x3f)) as usize
}
