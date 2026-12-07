//! Provides the fixed-point angles and vectors of the chocobo race.
//!
//! Angles use `0x1000` units per turn. Vectors use course units on Y-up
//! axes. The race module computes these values through the FPU and
//! truncates toward zero; the helpers do the same.

use bevy::math::IVec3;
use lifestream_fixed::vector;
use std::f64::consts::TAU;

/// Returns the heading of a horizontal direction.
///
/// `x` and `z` are the components of a unit vector in Q12. The heading moves
/// by `(sin, -cos)` in X and Z. The table of the race module holds
/// `trunc(acos((i - 4096) / 4096) * 4096 / 2pi)` for `i` in `0..8192`.
pub(crate) fn heading(x: i32, z: i32) -> i32 {
    let x = x as i16;
    let z = z as i16;
    if x >= 0x1000 {
        return 0x400;
    }
    if x < -0xfff {
        return 0xc00;
    }
    let index = (i32::from(x) + 0x1000) & 0x1fff;
    if z < 1 {
        (acos_table(0x2000 - index) + 0xc00) & 0xfff
    } else {
        (acos_table(index) + 0x400) & 0xfff
    }
}

/// Returns the heading table value at `index`.
fn acos_table(index: i32) -> i32 {
    let cosine = f64::from(index - 0x1000) / 4096.0;
    (cosine.clamp(-1.0, 1.0).acos() * 4096.0 / TAU) as i32
}

/// Returns the heading from `from` to `to` on the horizontal plane.
pub(crate) fn heading_between(from: IVec3, to: IVec3) -> i32 {
    let direction = vector::normalize_f32(IVec3::new(to.x - from.x, 0, to.z - from.z));
    heading(direction.x, direction.z)
}

/// Divides with truncation toward zero; a zero divisor gives `0`.
pub(crate) fn div(numerator: i32, denominator: i32) -> i32 {
    if denominator == 0 {
        0
    } else {
        numerator.wrapping_div(denominator)
    }
}

/// Shifts right with truncation toward zero, as the compiled divisions by
/// powers of two do. The bias addition wraps like the original 32-bit
/// arithmetic.
pub(crate) fn shr(value: i32, shift: u32) -> i32 {
    let bias = if value < 0 { (1 << shift) - 1 } else { 0 };
    value.wrapping_add(bias) >> shift
}

/// Advances a 16-bit position by a Q12 movement accumulator and returns the
/// new position and accumulator.
///
/// The race keeps the sign bit and the fraction of the accumulator
/// (`& 0x80000fff`). A negative accumulator then holds a value near
/// `-2^31`; its whole part, `-524288 + n`, wraps to `n` in the 16-bit
/// position. The accumulator itself wraps on overflow.
pub(crate) fn advance(position: i32, accumulator: i32, step: i32) -> (i32, i32) {
    let accumulator = accumulator.wrapping_add(step);
    let position = position.wrapping_add(shr(accumulator, 12)) as i16 as i32;
    (position, (accumulator as u32 & 0x8000_0fff) as i32)
}
