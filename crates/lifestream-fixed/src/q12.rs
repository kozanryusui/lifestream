//! Q12 fixed-point factors.
//!
//! A [`Q12`] value stores `factor * 0x1000` in an `i32`. Products with
//! integers come in two roundings:
//!
//! | Form | Rule | Original form |
//! | --- | --- | --- |
//! | [`Q12::mul`] | `(a * b) >> 12` in 64 bits: rounds toward negative infinity | arithmetic shift |
//! | [`Q12::mul_trunc`] | `(a * b) / 0x1000` in 64 bits: rounds toward zero | signed division |
//! | [`Q12::mul_wrapping`] | `a.wrapping_mul(b) >> 12` in 32 bits | 32-bit product that can wrap |
//!
//! The 64-bit forms equal the 32-bit original for every product that fits an
//! `i32`; the results are truncated to `i32`.

use glam::{IVec2, IVec3};
use std::ops::Neg;

/// Fixed-point factor with `0x1000` for 1.0.
///
/// Sine and cosine results, scales and blend weights use this type. Native
/// distances and positions stay plain integers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Q12(pub i32);

impl Q12 {
    /// Number of fraction bits.
    pub const SHIFT: u32 = 12;
    /// Factor 1.0, raw `0x1000`.
    pub const ONE: Q12 = Q12(0x1000);
    /// Factor 0.0.
    pub const ZERO: Q12 = Q12(0);

    /// Converts an integer to a factor: `value << 12`.
    ///
    /// The shift wraps in 32 bits like the original.
    pub const fn from_int(value: i32) -> Q12 {
        Q12(value << 12)
    }

    /// Returns the quotient `numerator / denominator` as a factor: `(numerator << 12) / denominator`.
    ///
    /// The shift wraps in 32 bits and the division rounds toward zero. A zero
    /// denominator gives [`Q12::ZERO`].
    pub const fn ratio(numerator: i32, denominator: i32) -> Q12 {
        match (numerator << 12).checked_div(denominator) {
            Some(quotient) => Q12(quotient),
            None => Q12::ZERO,
        }
    }

    /// Returns the integer part `raw >> 12`, rounded toward negative infinity.
    pub const fn floor(self) -> i32 {
        self.0 >> 12
    }

    /// Returns the factor as a float: `raw / 4096`.
    pub const fn to_f32(self) -> f32 {
        self.0 as f32 / 4096.0
    }

    /// Returns the factor as a double: `raw / 4096`.
    pub const fn to_f64(self) -> f64 {
        self.0 as f64 / 4096.0
    }

    /// Converts a float factor, truncating `value * 4096` toward zero.
    pub fn from_f32_trunc(value: f32) -> Q12 {
        Q12((value * 4096.0) as i32)
    }

    /// Converts a float factor, rounding `value * 4096` half away from zero.
    pub fn from_f32_round(value: f32) -> Q12 {
        Q12((value * 4096.0).round() as i32)
    }

    /// Converts a double factor, truncating `value * 4096` toward zero.
    pub fn from_f64_trunc(value: f64) -> Q12 {
        Q12((value * 4096.0) as i32)
    }

    /// Converts a double factor, rounding `value * 4096` half away from zero.
    pub fn from_f64_round(value: f64) -> Q12 {
        Q12((value * 4096.0).round() as i32)
    }

    /// Returns `(self * value) >> 12`, rounded toward negative infinity.
    pub const fn mul(self, value: i32) -> i32 {
        ((self.0 as i64 * value as i64) >> 12) as i32
    }

    /// Returns `(self * value) / 0x1000`, rounded toward zero.
    pub const fn mul_trunc(self, value: i32) -> i32 {
        ((self.0 as i64 * value as i64) / 0x1000) as i32
    }

    /// Returns `self.wrapping_mul(value) >> 12` in 32 bits.
    pub const fn mul_wrapping(self, value: i32) -> i32 {
        self.0.wrapping_mul(value) >> 12
    }

    /// Returns the product of two factors, rounded toward negative infinity.
    pub const fn mul_q12(self, other: Q12) -> Q12 {
        Q12(self.mul(other.0))
    }

    /// Returns `1.0 - self`.
    pub const fn complement(self) -> Q12 {
        Q12(0x1000 - self.0)
    }

    /// Returns `(self * component) >> 12` for each component, rounded toward negative infinity.
    pub fn mul_ivec2(self, vector: IVec2) -> IVec2 {
        IVec2::new(self.mul(vector.x), self.mul(vector.y))
    }

    /// Returns `(self * component) >> 12` for each component, rounded toward negative infinity.
    pub fn mul_ivec3(self, vector: IVec3) -> IVec3 {
        IVec3::new(self.mul(vector.x), self.mul(vector.y), self.mul(vector.z))
    }

    /// Blends the vector `from` toward `to` for each component, as [`Q12::lerp`] does.
    pub fn lerp_ivec2(self, from: IVec2, to: IVec2) -> IVec2 {
        IVec2::new(self.lerp(from.x, to.x), self.lerp(from.y, to.y))
    }

    /// Blends the vector `from` toward `to` for each component, as [`Q12::lerp`] does.
    pub fn lerp_ivec3(self, from: IVec3, to: IVec3) -> IVec3 {
        IVec3::new(
            self.lerp(from.x, to.x),
            self.lerp(from.y, to.y),
            self.lerp(from.z, to.z),
        )
    }

    /// Blends `from` toward `to`: `(from * (0x1000 - self) + to * self) >> 12`.
    ///
    /// The sum evaluates in 64 bits and rounds toward negative infinity.
    pub const fn lerp(self, from: i32, to: i32) -> i32 {
        let sum = from as i64 * (0x1000 - self.0 as i64) + to as i64 * self.0 as i64;
        (sum >> 12) as i32
    }
}

impl Neg for Q12 {
    type Output = Q12;

    /// Negates the factor.
    fn neg(self) -> Q12 {
        Q12(-self.0)
    }
}
