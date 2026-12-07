//! Angles in `0x1000` units per turn.
//!
//! The arctangent variants differ in how they convert radians to units:
//!
//! | Constructor | Rule |
//! | --- | --- |
//! | [`Angle::atan2`] | `atan2(y, x) * 4096 / TAU` in `f64`, truncated toward zero |
//! | [`Angle::atan2_degrees`] | `atan2(y, x)` in degrees, `* 4096.0 / 360.0` in two roundings, truncated |
//! | [`Angle::atan2_degrees_folded`] | `atan2(y, x)` in degrees times the folded `f64` constant `4096.0 / 360.0`, truncated |

use std::f32::consts::TAU;
use std::f64::consts::TAU as TAU_F64;

/// Angle in `0x1000` units per turn; positive angles turn counterclockwise in native axes.
///
/// The value is not wrapped; [`Angle::masked`] and [`Angle::wrap_half`] wrap
/// it where the original does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Angle(pub i32);

impl Angle {
    /// Units per turn.
    pub const TURN: i32 = 0x1000;
    /// Radians per unit in `f32`: `TAU / 4096`.
    pub const RADIANS_PER_UNIT: f32 = TAU / 4096.0;
    /// Radians per unit in `f64`: `TAU / 4096`.
    pub const RADIANS_PER_UNIT_F64: f64 = TAU_F64 / 4096.0;

    /// Returns the angle in `f32` radians: `units * (TAU / 4096)`.
    pub fn radians(self) -> f32 {
        self.0 as f32 * Self::RADIANS_PER_UNIT
    }

    /// Returns the angle in `f64` radians: `units * (TAU / 4096)`.
    pub fn radians_f64(self) -> f64 {
        f64::from(self.0) * Self::RADIANS_PER_UNIT_F64
    }

    /// Converts fractional units to `f32` radians: `units * (TAU / 4096)`.
    ///
    /// The result equals `units * TAU / 4096.0` bit for bit, because the
    /// division by 4096 is exact.
    pub const fn radians_from_units(units: f32) -> f32 {
        units * Self::RADIANS_PER_UNIT
    }

    /// Converts `f32` radians to fractional units: `radians / (TAU / 4096)`.
    pub fn units_from_radians(radians: f32) -> f32 {
        radians / Self::RADIANS_PER_UNIT
    }

    /// Returns the angle wrapped to `0..0x1000`, as the original's `& 0xfff`.
    pub const fn masked(self) -> Angle {
        Angle(self.0 & 0xfff)
    }

    /// Returns the angle moved by one turn into `-0x800..=0x800` when it lies within one turn of that range.
    pub const fn wrap_half(self) -> Angle {
        if self.0 > 0x800 {
            Angle(self.0 - Self::TURN)
        } else if self.0 < -0x800 {
            Angle(self.0 + Self::TURN)
        } else {
            self
        }
    }

    /// Returns the angle of `(x, y)`: `atan2(y, x) * 4096 / TAU` in `f64`, truncated toward zero.
    pub fn atan2(y: i32, x: i32) -> Angle {
        Angle((f64::from(y).atan2(f64::from(x)) * 4096.0 / TAU_F64) as i32)
    }

    /// Returns the angle of `(x, y)` through degrees: `degrees * 4096.0 / 360.0`, truncated toward zero.
    pub fn atan2_degrees(y: i32, x: i32) -> Angle {
        Angle((f64::from(y).atan2(f64::from(x)).to_degrees() * 4096.0 / 360.0) as i32)
    }

    /// Returns the angle of `(x, y)` through degrees: `degrees * (4096.0 / 360.0)`, truncated toward zero.
    pub fn atan2_degrees_folded(y: i32, x: i32) -> Angle {
        Angle((f64::from(y).atan2(f64::from(x)).to_degrees() * (4096.0 / 360.0)) as i32)
    }
}

impl From<i32> for Angle {
    /// Wraps a raw angle in `0x1000` units per turn.
    fn from(units: i32) -> Angle {
        Angle(units)
    }
}

impl From<i16> for Angle {
    /// Wraps a native signed 16-bit angle word in `0x1000` units per turn.
    fn from(units: i16) -> Angle {
        Angle(i32::from(units))
    }
}

impl From<u16> for Angle {
    /// Wraps a native unsigned 16-bit angle word in `0x1000` units per turn.
    fn from(units: u16) -> Angle {
        Angle(i32::from(units))
    }
}
