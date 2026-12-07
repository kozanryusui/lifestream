//! Converts between native battle coordinates and Bevy world units.
//!
//! Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at [`BATTLE_SCALE`] (`0.01`
//! Bevy units per native unit). Native angles use `0x1000` units per turn and
//! Q12 results use `0x1000` for 1.0.
//!
//! # Variants
//!
//! The original routines convert with different precision and rounding.
//! Definitions use the variant that matches the routine they reproduce. The
//! variants differ only in the lowest bits or in the sign of zero, but those
//! differences can change a truncated or rounded native value.
//!
//! | Function | Input | Rule |
//! | --- | --- | --- |
//! | [`world`] | native `IVec3` | Negates the integers before the float conversion; zero stays `+0.0`. |
//! | [`world_float`] | native `IVec3` | Negates after the float conversion; zero Y and Z become `-0.0`. |
//! | [`world_vec`] | native `Vec3` | Negates the floats. |
//! | [`native`] | Bevy `Vec3` | Rounds to whole native units. |
//! | [`native_trunc`] | Bevy `Vec3` | Truncates toward zero to whole native units. |
//! | [`native_vec`] | Bevy `Vec3` | Keeps the fractional native units. |
//! | [`turn_trunc`] | native `IVec3`, Bevy rotation | Turns the vector in Bevy axes and truncates back to native units. |
//! | [`velocity`], [`velocity_vec`] | native per-frame offset | [`world`] or [`world_vec`] times [`BATTLE_RATE`], in Bevy units per second. |
//! | [`acceleration`] | native per-frame² change | [`world`] times [`BATTLE_RATE`]², in Bevy units per second². |
//! | [`sin_scaled_floor`], [`cos_scaled_floor`] | float angle, scale | Uses `f32` radians, multiplies by the scale in `f32`, rounds toward negative infinity. |
//! | [`turn_axis_q12`] | Q12 vector, Q12 axis, angle | Builds the integer Q12 axis-angle matrix and turns in `f32`, truncates. |
//!
//! Integer sines and cosines come from [`Trig`], and integer vector lengths
//! and normalization from [`lifestream_fixed::vector`].

use lifestream_battle::authoring::{BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Trig, Q12};

use bevy::prelude::*;

/// Converts a native point or offset to Bevy world units: `(x, -y, -z) * 0.01`, negating the integers.
pub(crate) fn world(native: IVec3) -> Vec3 {
    Vec3::new(native.x as f32, -native.y as f32, -native.z as f32) * BATTLE_SCALE
}

/// Converts a native point or offset to Bevy world units: `(x, -y, -z) * 0.01`, negating the floats.
pub(crate) fn world_float(native: IVec3) -> Vec3 {
    Vec3::new(native.x as f32, -(native.y as f32), -(native.z as f32)) * BATTLE_SCALE
}

/// Converts a fractional native point or offset to Bevy world units: `(x, -y, -z) * 0.01`.
pub(crate) fn world_vec(native: Vec3) -> Vec3 {
    Vec3::new(native.x, -native.y, -native.z) * BATTLE_SCALE
}

/// Converts a Bevy world position to native units: `(x, -y, -z) / 0.01`, rounded.
pub(crate) fn native(world: Vec3) -> IVec3 {
    native_vec(world).round().as_ivec3()
}

/// Converts a Bevy world position to fractional native units: `(x, -y, -z) / 0.01`.
pub(crate) fn native_vec(world: Vec3) -> Vec3 {
    Vec3::new(world.x, -world.y, -world.z) / BATTLE_SCALE
}

/// Converts a Bevy world position to native units: `(x, -y, -z) / 0.01`, truncated toward zero.
pub(crate) fn native_trunc(world: Vec3) -> IVec3 {
    native_vec(world).trunc().as_ivec3()
}

/// Turns a native vector by a Bevy rotation and truncates the result to native units.
///
/// The vector converts with [`world`], turns in Bevy axes and converts back with [`native_trunc`].
pub(crate) fn turn_trunc(rotation: Quat, native: IVec3) -> IVec3 {
    native_trunc(rotation * world(native))
}

/// Converts a native displacement per battle frame to Bevy units per second: [`world`] times [`BATTLE_RATE`].
pub(crate) fn velocity(native: IVec3) -> Vec3 {
    world(native) * BATTLE_RATE
}

/// Converts a fractional native displacement per battle frame to Bevy units per second: [`world_vec`] times [`BATTLE_RATE`].
pub(crate) fn velocity_vec(native: Vec3) -> Vec3 {
    world_vec(native) * BATTLE_RATE
}

/// Converts a native velocity change per battle frame to Bevy units per second squared: [`world`] times `BATTLE_RATE²`.
pub(crate) fn acceleration(native: IVec3) -> Vec3 {
    world(native) * (BATTLE_RATE * BATTLE_RATE)
}

/// Truncates each component to signed 16 bits, as native word fields store them.
pub(crate) fn wrap(vector: IVec3) -> IVec3 {
    IVec3::new(word(vector.x), word(vector.y), word(vector.z))
}

/// Truncates a value to signed 16 bits, as a native word field stores it.
pub(crate) const fn word(value: i32) -> i32 {
    value as i16 as i32
}

/// Returns `floor(sin(angle) * value)` for an angle in `0x1000` units per turn, given as `f32`.
///
/// It stands in for the Q12 product `sin(angle) * value >> 12` with an `f32`
/// sine that is not rounded to Q12; `value` is in native units.
pub(crate) fn sin_scaled_floor(angle: f32, value: f32) -> f32 {
    ((angle * Angle::RADIANS_PER_UNIT).sin() * value).floor()
}

/// Returns `floor(cos(angle) * value)` for an angle in `0x1000` units per turn, given as `f32`.
///
/// It stands in for the Q12 product `cos(angle) * value >> 12` with an `f32`
/// sine that is not rounded to Q12; `value` is in native units.
pub(crate) fn cos_scaled_floor(angle: f32, value: f32) -> f32 {
    ((angle * Angle::RADIANS_PER_UNIT).cos() * value).floor()
}

/// Turns Q12 `vector` about Q12 unit `axis` by `angle` native units and truncates each component.
///
/// A positive angle turns counterclockwise about the axis in native axes
/// (right-hand rule). The rotation matrix is built in Q12 integers from the
/// truncated sine and cosine `s` and `c`:
/// `m = c * I + (0x1000 - c) * a * aᵀ + s * [a]×`, every product shifts right by 12 and every entry wraps to a
/// signed 16-bit word. The turn divides each entry by `0x1000` in `f32`, sums
/// the three products exactly and rounds the sum to `f32` before the
/// truncation.
///
/// `axis` must have components in `-0x1000..=0x1000` and `vector` components
/// of magnitude below `2^24`. A zero axis gives the matrix `c * I`, so the
/// result is the vector scaled by `c / 0x1000`.
pub(crate) fn turn_axis_q12(vector: IVec3, axis: IVec3, angle: i32) -> IVec3 {
    let (Q12(sin), Q12(cos)) = Trig::DegreesTrunc.sin_cos(Angle(angle));
    let q12 = |a: i32, b: i32| Q12(a).mul_wrapping(b);
    let [x, y, z] = axis.to_array();
    let rest = 0x1000 - cos;
    let diagonal = |square: i32| word(word(square) + word(q12(0x1000 - square, cos)));
    let plus = |a: i32, b: i32, c: i32| word(word(q12(q12(a, b), rest)) + word(q12(c, sin)));
    let minus = |a: i32, b: i32, c: i32| word(word(q12(q12(a, b), rest)) - word(q12(c, sin)));
    let rows = [
        [diagonal(q12(x, x)), minus(x, y, z), plus(x, z, y)],
        [plus(x, y, z), diagonal(q12(y, y)), minus(y, z, x)],
        [minus(x, z, y), plus(y, z, x), diagonal(q12(z, z))],
    ];
    let lanes = vector.as_vec3().to_array().map(f64::from);
    let turned = rows.map(|row| {
        // Each Q12 entry over 0x1000 is exact in `f32`; the three products and
        // their sum fit the 53-bit mantissa, so only the `f32` store rounds.
        let sum: f64 = row
            .iter()
            .zip(lanes)
            .map(|(entry, lane)| f64::from(Q12(*entry).to_f32()) * lane)
            .sum();
        sum as f32 as i32
    });
    IVec3::from_array(turned)
}
