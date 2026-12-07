//! Provides the fixed-point angles, matrices and vectors of the bike simulation.
//!
//! Angles use `0x1000` units per turn. Matrices hold Q12 values (`0x1000` is
//! `1.0`) in row-major order and apply to column vectors. Vectors use PSX
//! world units with Y pointing down. Divisions truncate toward zero.

use bevy::math::{IVec3, Mat3 as FloatMat3, Vec3};
use lifestream_fixed::{Angle, Trig};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64Round;

/// Angle units per full turn.
pub(crate) const FULL_TURN: i32 = 0x1000;

/// Fixed-point value of `1.0` in Q12.
const ONE: i64 = 0x1000;

/// Interpolates between two angles across the shorter arc.
///
/// `fraction` is in 1/256 units. The result starts at `from` without wrapping,
/// so callers that need `0..0x1000` must wrap it.
pub(crate) fn lerp_angle(from: i32, to: i32, fraction: i32) -> i32 {
    let mut start = from;
    let mut end = to;
    if end - start > 0x800 {
        start += FULL_TURN;
    }
    if start - end > 0x800 {
        end += FULL_TURN;
    }
    from + (((end - start) * fraction) >> 8)
}

/// Q12 rotation matrix.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mat3(pub [[i32; 3]; 3]);

impl Default for Mat3 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat3 {
    /// Returns the identity matrix.
    pub(crate) fn identity() -> Self {
        Self([[0x1000, 0, 0], [0, 0x1000, 0], [0, 0, 0x1000]])
    }

    /// Returns the rotation about X.
    pub(crate) fn rot_x(angle: i32) -> Self {
        let (s, c) = (TRIG.sin(Angle(angle)), TRIG.cos(Angle(angle)));
        Self([[0x1000, 0, 0], [0, c.0, (-s).0], [0, s.0, c.0]])
    }

    /// Returns the rotation about Y; angle `0x400` turns +Z toward +X.
    pub(crate) fn rot_y(angle: i32) -> Self {
        let (s, c) = (TRIG.sin(Angle(angle)), TRIG.cos(Angle(angle)));
        Self([[c.0, 0, s.0], [0, 0x1000, 0], [(-s).0, 0, c.0]])
    }

    /// Returns the rotation about Z; angle `0x400` turns +X toward +Y.
    pub(crate) fn rot_z(angle: i32) -> Self {
        let (s, c) = (TRIG.sin(Angle(angle)), TRIG.cos(Angle(angle)));
        Self([[c.0, (-s).0, 0], [s.0, c.0, 0], [0, 0, 0x1000]])
    }

    /// Returns `self * other` with truncated Q12 products.
    pub(crate) fn mul(&self, other: &Self) -> Self {
        let mut out = [[0; 3]; 3];
        for (row, out_row) in out.iter_mut().enumerate() {
            for (column, cell) in out_row.iter_mut().enumerate() {
                let sum: i64 = (0..3)
                    .map(|k| i64::from(self.0[row][k]) * i64::from(other.0[k][column]))
                    .sum();
                *cell = (sum / ONE) as i32;
            }
        }
        Self(out)
    }

    /// Returns `self * vector` with truncated Q12 products.
    pub(crate) fn apply(&self, vector: IVec3) -> IVec3 {
        let v = vector.to_array().map(i64::from);
        let row = |r: &[i32; 3]| {
            ((i64::from(r[0]) * v[0] + i64::from(r[1]) * v[1] + i64::from(r[2]) * v[2]) / ONE)
                as i32
        };
        IVec3::new(row(&self.0[0]), row(&self.0[1]), row(&self.0[2]))
    }

    /// Returns the matrix as a float rotation in PSX axes.
    pub(crate) fn to_float(&self) -> FloatMat3 {
        let column = |c: usize| {
            Vec3::new(
                self.0[0][c] as f32,
                self.0[1][c] as f32,
                self.0[2][c] as f32,
            ) / 4096.0
        };
        FloatMat3::from_cols(column(0), column(1), column(2))
    }
}

/// Holds pitch, yaw and roll in angle units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Angles {
    /// Rotation about X.
    pub pitch: i32,
    /// Rotation about Y.
    pub yaw: i32,
    /// Rotation about Z.
    pub roll: i32,
}

impl Angles {
    /// Returns the rotation `Ry(yaw) * Rx(pitch) * Rz(roll)`.
    pub(crate) fn matrix(&self) -> Mat3 {
        Mat3::rot_y(self.yaw)
            .mul(&Mat3::rot_x(self.pitch))
            .mul(&Mat3::rot_z(self.roll))
    }
}

/// Holds a world position and orientation in PSX axes.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Placement {
    /// Position in world units.
    pub position: IVec3,
    /// Orientation.
    pub angles: Angles,
}

impl Placement {
    /// Returns the placement moved by an offset in the local axes of this placement.
    pub(crate) fn offset(&self, delta: IVec3) -> Self {
        Self {
            position: self.position + self.angles.matrix().apply(delta),
            angles: self.angles,
        }
    }
}
