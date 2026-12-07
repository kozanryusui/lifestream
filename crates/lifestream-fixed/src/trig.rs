//! Sine and cosine variants of the original routines.
//!
//! Every variant returns `sin(angle) * 0x1000` or `cos(angle) * 0x1000` as a
//! [`Q12`]. The variants differ in the float precision, the angle mask, the
//! rounding and the cosine source:
//!
//! | Variant | Radians | Mask | Rounding | Cosine |
//! | --- | --- | --- | --- | --- |
//! | [`Trig::F64Round`] | `f64` | none | half away from zero | cosine |
//! | [`Trig::F64RoundMasked`] | `f64` | `& 0xfff` | half away from zero | sine of `angle + 0x400` |
//! | [`Trig::F64Trunc`] | `f64` | none | toward zero | cosine |
//! | [`Trig::F64TruncF32Tau`] | `f64` with the `f32` value of `TAU` | none | toward zero | cosine |
//! | [`Trig::F32Round`] | `f32` | none | half away from zero | cosine |
//! | [`Trig::F32RoundShifted`] | `f32` | none | half away from zero | sine of `angle + 0x400` |
//! | [`Trig::F32RoundMasked`] | `f32` | `& 0xfff` | half away from zero | cosine |
//! | [`Trig::F32Trunc`] | `f32` | none | toward zero | cosine |
//! | [`Trig::DegreesTrunc`] | `f32` degrees of `0.087_890_63` per unit, `f64` sine | none | toward zero | cosine |
//! | [`Trig::DegreesTruncShifted`] | as [`Trig::DegreesTrunc`] | none | toward zero | sine of `angle + 0x400` |
//! | [`Trig::DegreesF32Trunc`] | `f32` degrees of `0.087_890_63` per unit, `f32` sine | none | toward zero | cosine |
//! | [`Trig::DegreesF64Trunc`] | `f32` degrees of `360 / 4096` per unit, `f64` radians | none | toward zero | cosine |
//!
//! The `0.087_890_63` literal is the nearest `f32` above `360 / 4096`; the
//! routines that use it keep it.

use crate::{Angle, Q12};

use std::f32::consts::{PI, TAU as TAU_F32};
use std::f64::consts::TAU;

/// Selects the sine and cosine routine a caller reproduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trig {
    /// `f64` radians, rounded, direct cosine.
    F64Round,
    /// `f64` radians of the masked angle, rounded, cosine as the sine of `angle + 0x400`.
    F64RoundMasked,
    /// `f64` radians, truncated, direct cosine.
    F64Trunc,
    /// `f64` radians computed with the `f32` value of `TAU`, truncated, direct cosine.
    F64TruncF32Tau,
    /// `f32` radians, rounded, direct cosine.
    F32Round,
    /// `f32` radians, rounded, cosine as the sine of `angle + 0x400`.
    F32RoundShifted,
    /// `f32` radians of the masked angle, rounded, direct cosine.
    F32RoundMasked,
    /// `f32` radians, truncated, direct cosine.
    F32Trunc,
    /// `f32` degrees through the `0.087_890_63` literal, `f64` sine, truncated, direct cosine.
    DegreesTrunc,
    /// As [`Trig::DegreesTrunc`], with the cosine as the sine of `angle + 0x400`.
    DegreesTruncShifted,
    /// `f32` degrees through the `0.087_890_63` literal, `f32` sine, truncated, direct cosine.
    DegreesF32Trunc,
    /// `f32` degrees of `360 / 4096`, `f64` radians, truncated, direct cosine.
    DegreesF64Trunc,
}

impl Trig {
    /// Returns `sin(angle) * 0x1000` with the precision and rounding of the variant.
    pub fn sin(self, angle: Angle) -> Q12 {
        self.evaluate(angle, false)
    }

    /// Returns `cos(angle) * 0x1000` with the precision, rounding and cosine source of the variant.
    pub fn cos(self, angle: Angle) -> Q12 {
        match self {
            Trig::F64RoundMasked | Trig::F32RoundShifted | Trig::DegreesTruncShifted => {
                self.sin(Angle(angle.0.wrapping_add(0x400)))
            }
            _ => self.evaluate(angle, true),
        }
    }

    /// Returns the sine and the cosine of `angle`.
    pub fn sin_cos(self, angle: Angle) -> (Q12, Q12) {
        (self.sin(angle), self.cos(angle))
    }

    /// Evaluates the sine or, with `cosine`, the direct cosine of the variant.
    fn evaluate(self, angle: Angle, cosine: bool) -> Q12 {
        let wave = |radians: f64| if cosine { radians.cos() } else { radians.sin() };
        let wave_f32 = |radians: f32| if cosine { radians.cos() } else { radians.sin() };
        match self {
            Trig::F64Round => {
                Q12((wave(f64::from(angle.0) * TAU / 4096.0) * 4096.0).round() as i32)
            }
            Trig::F64RoundMasked => {
                Q12((wave(angle.masked().radians_f64()) * 4096.0).round() as i32)
            }
            Trig::F64Trunc => Q12((wave(f64::from(angle.0) * TAU / 4096.0) * 4096.0) as i32),
            Trig::F64TruncF32Tau => {
                Q12((wave(f64::from(angle.0) * f64::from(TAU_F32) / 4096.0) * 4096.0) as i32)
            }
            Trig::F32Round | Trig::F32RoundShifted => {
                Q12((wave_f32(angle.radians()) * 4096.0).round() as i32)
            }
            Trig::F32RoundMasked => {
                Q12((wave_f32(angle.masked().radians()) * 4096.0).round() as i32)
            }
            Trig::F32Trunc => Q12((wave_f32(angle.radians()) * 4096.0) as i32),
            Trig::DegreesTrunc | Trig::DegreesTruncShifted => {
                let degrees = angle.0 as f32 * 0.087_890_63;
                let radians = degrees * (PI / 180.0);
                Q12((wave(f64::from(radians)) * 4096.0) as i32)
            }
            Trig::DegreesF32Trunc => {
                let degrees = angle.0 as f32 * 0.087_890_63;
                Q12((wave_f32(degrees * (PI / 180.0)) * 4096.0) as i32)
            }
            Trig::DegreesF64Trunc => {
                let degrees = angle.0 as f32 * (360.0 / 4096.0);
                Q12((wave(f64::from(degrees).to_radians()) * 4096.0) as i32)
            }
        }
    }
}
