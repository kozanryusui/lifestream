//! Converts native angles and effect rotation builders to Bevy rotations.
//!
//! Native angles use `0x1000` units per turn. Native Y and Z point opposite to
//! Bevy Y and Z, so angles about native Y and Z change sign in Bevy, and angles
//! about X keep it. Battle matrices act on column vectors: in a product the
//! rightmost rotation turns a vector first.
//!
//! # Builders
//!
//! Effects build a rotation from three native angles with one of three
//! builders. The builders differ only when two or more angles are nonzero, so
//! a conversion must use the builder of the routine it reproduces.
//!
//! | Original builder | Product | Turns first | Function |
//! | --- | --- | --- | --- |
//! | `00662ad8` | `Ry * Rx * Rz` | Z, then X, then Y | [`euler_yxz`] |
//! | `006628de` | `Rx * Ry * Rz` | Z, then Y, then X | [`euler_xyz`] |
//! | `00662cd2` | `Rz * Ry * Rx` | X, then Y, then Z | [`euler_zyx`] |
//!
//! The append helpers `006625ab`, `006626bc` and `006627cd` multiply a further
//! X, Y or Z rotation from the left, so it turns a vector after the existing
//! rotation: [`append_pitch`], [`append_yaw`] and [`append_roll`].

use crate::catalog::BATTLE_RATE;

use bevy::prelude::*;
use lifestream_fixed::Angle;

/// Supplies native X, Y and Z angles to the rotation builders.
///
/// Integer angles come from native word fields; fractional angles come from
/// interpolated or scaled native values.
pub trait NativeAngles {
    /// Returns the X, Y and Z angles in radians about the native axes.
    fn radians(&self) -> Vec3;
}

impl NativeAngles for IVec3 {
    /// Returns the integer angles in radians about the native axes.
    fn radians(&self) -> Vec3 {
        self.as_vec3() * Angle::RADIANS_PER_UNIT
    }
}

impl NativeAngles for Vec3 {
    /// Returns the fractional angles in radians about the native axes.
    fn radians(&self) -> Vec3 {
        *self * Angle::RADIANS_PER_UNIT
    }
}

/// Converts angles of the `Ry * Rx * Rz` builder (`00662ad8`) to a Bevy rotation.
pub fn euler_yxz(angles: impl NativeAngles) -> Quat {
    let radians = angles.radians();
    Quat::from_euler(EulerRot::YXZ, -radians.y, radians.x, -radians.z)
}

/// Converts angles of the `Rx * Ry * Rz` builder (`006628de`) to a Bevy rotation.
pub fn euler_xyz(angles: impl NativeAngles) -> Quat {
    let radians = angles.radians();
    Quat::from_euler(EulerRot::XYZ, radians.x, -radians.y, -radians.z)
}

/// Converts angles of the `Rz * Ry * Rx` builder (`00662cd2`) to a Bevy rotation.
pub fn euler_zyx(angles: impl NativeAngles) -> Quat {
    let radians = angles.radians();
    Quat::from_euler(EulerRot::ZYX, -radians.z, -radians.y, radians.x)
}

/// Converts a rate in native angle units per battle frame to radians per second.
///
/// The sign stays; rates about native Y or Z need [`spin_rate`] or a negation
/// to turn the same way about Bevy Y or Z.
pub fn angular_rate(units: f32) -> f32 {
    units * Angle::RADIANS_PER_UNIT * BATTLE_RATE
}

/// Converts native X, Y and Z rates in angle units per battle frame to Bevy radians per second.
///
/// Rates about native Y and Z change sign, because those axes point opposite
/// to Bevy Y and Z.
pub fn spin_rate(rates: impl NativeAngles) -> Vec3 {
    let radians = rates.radians();
    Vec3::new(radians.x, -radians.y, -radians.z) * BATTLE_RATE
}

/// Turns `rotation` further about native X by `angle` native units, as `006625ab` does.
pub fn append_pitch(rotation: Quat, angle: i32) -> Quat {
    Quat::from_rotation_x(Angle(angle).radians()) * rotation
}

/// Turns `rotation` further about native Y by `angle` native units, as `006626bc` does.
pub fn append_yaw(rotation: Quat, angle: i32) -> Quat {
    Quat::from_rotation_y(-Angle(angle).radians()) * rotation
}

/// Turns `rotation` further about native Z by `angle` native units, as `006627cd` does.
pub fn append_roll(rotation: Quat, angle: i32) -> Quat {
    Quat::from_rotation_z(-Angle(angle).radians()) * rotation
}

/// Converts a native rotation matrix to the Bevy rotation that acts on Bevy axes.
///
/// A native rotation `R` converts to `C * R * C` with `C = diag(1, -1, -1)`.
pub fn from_native_matrix(native: &Mat3) -> Quat {
    let flip = Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));
    Quat::from_mat3(&(flip * *native * flip))
}
