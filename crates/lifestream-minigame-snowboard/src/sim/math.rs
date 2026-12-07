//! Provides the fixed-point and float math of the snowboard simulation.
//!
//! Angles use `0x1000` units per turn unless a function takes radians.
//! Vectors use PSX world axes with Y pointing down. The module computes its
//! fixed-point values through the FPU and truncates toward zero; the helpers
//! do the same.

use lifestream_fixed::{Angle, Trig};
use std::f32::consts::{PI, TAU};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64TruncF32Tau;

/// Fixed-point value of `1.0` in Q12.
pub(crate) const ONE: i32 = 0x1000;
/// Radians per angle unit: `2 pi / 4096`.
pub(crate) const RADIANS_PER_UNIT: f32 = 0.001_533_980_8;
/// Angle units per radian: `4096 / (2 pi)`.
pub(crate) const UNITS_PER_RADIAN: f32 = 651.898_6;

/// Divides by `0x1000` and truncates toward zero.
pub(crate) fn q12(value: i32) -> i32 {
    value / ONE
}

/// Wraps an angle in radians into `0..=2 pi` by whole turns.
pub(crate) fn wrap_radians(mut angle: f32) -> f32 {
    while angle > TAU {
        angle -= TAU;
    }
    while angle < 0.0 {
        angle += TAU;
    }
    angle
}

/// Turns `current` toward `target` by at most `step` radians along the
/// shorter way and returns the wrapped result.
pub(crate) fn turn_toward(target: f32, current: f32, step: f32) -> f32 {
    let mut difference = wrap_radians(target) - wrap_radians(current);
    if difference < 0.0 {
        difference += TAU;
    }
    let delta = if difference >= PI {
        (difference - TAU).max(-step)
    } else {
        difference.min(step)
    };
    wrap_radians(current + delta)
}

/// Holds a Q12 3x3 matrix in row-major order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mat3q(pub [i16; 9]);

impl Mat3q {
    /// Returns the Y rotation `[c 0 s; 0 1 0; -s 0 c]` of an angle in units.
    pub(crate) fn rotation_y(angle: i16) -> Self {
        let s = TRIG.sin(Angle::from(angle)).0 as i16;
        let c = TRIG.cos(Angle::from(angle)).0 as i16;
        Self([c, 0, s, 0, 0x1000, 0, -s, 0, c])
    }

    /// Returns the X rotation `[1 0 0; 0 c -s; 0 s c]` of an angle in units.
    pub(crate) fn rotation_x(angle: i16) -> Self {
        let s = TRIG.sin(Angle::from(angle)).0 as i16;
        let c = TRIG.cos(Angle::from(angle)).0 as i16;
        Self([0x1000, 0, 0, 0, c, -s, 0, s, c])
    }

    /// Returns the Z rotation `[c -s 0; s c 0; 0 0 1]` of an angle in units.
    pub(crate) fn rotation_z(angle: i16) -> Self {
        let s = TRIG.sin(Angle::from(angle)).0 as i16;
        let c = TRIG.cos(Angle::from(angle)).0 as i16;
        Self([c, -s, 0, s, c, 0, 0, 0, 0x1000])
    }

    /// Returns the product `self * other`; each element truncates the Q12
    /// sum toward zero.
    pub(crate) fn mul(&self, other: &Self) -> Self {
        let mut result = [0i16; 9];
        for row in 0..3 {
            for column in 0..3 {
                let sum: i32 = (0..3)
                    .map(|k| i32::from(self.0[row * 3 + k]) * i32::from(other.0[k * 3 + column]))
                    .sum();
                result[row * 3 + column] = q12(sum) as i16;
            }
        }
        Self(result)
    }

    /// Returns `self * vector` with each component truncated toward zero.
    pub(crate) fn apply(&self, vector: [i32; 3]) -> [i32; 3] {
        let row = |r: usize| {
            q12(i32::from(self.0[r * 3]) * vector[0]
                + i32::from(self.0[r * 3 + 1]) * vector[1]
                + i32::from(self.0[r * 3 + 2]) * vector[2])
        };
        [row(0), row(1), row(2)]
    }

    /// Returns `self * vector` with each component saturated to `i16`.
    pub(crate) fn apply_short(&self, vector: [i16; 3]) -> [i16; 3] {
        self.apply(vector.map(i32::from))
            .map(|value| value.clamp(-0x8000, 0x7fff) as i16)
    }

    /// Returns `self * vector` of a large vector through the FPU: each
    /// component is `trunc(sum / 4096)`.
    pub(crate) fn apply_wide(&self, vector: [i32; 3]) -> [i32; 3] {
        let row = |r: usize| {
            ((f64::from(self.0[r * 3]) * f64::from(vector[0])
                + f64::from(self.0[r * 3 + 1]) * f64::from(vector[1])
                + f64::from(self.0[r * 3 + 2]) * f64::from(vector[2]))
                / 4096.0) as i32
        };
        [row(0), row(1), row(2)]
    }
}

/// Rotates a float vector about Y by `angle` radians: `x' = c x + s z`,
/// `z' = -s x + c z`.
pub(crate) fn rotate_y(angle: f32, vector: [f32; 3]) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [
        c * vector[0] + s * vector[2],
        vector[1],
        -s * vector[0] + c * vector[2],
    ]
}
