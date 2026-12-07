//! Integer vector lengths, normalization and cross products.
//!
//! | Function | Rule |
//! | --- | --- |
//! | [`isqrt`] | `f64` square root, truncated; `0` for values below 1 |
//! | [`length`] | `i64` sum of squares, then [`isqrt`] |
//! | [`normalize_f32`] | `f32` components and length, `0x1000 / length` scale, truncated |
//! | [`normalize_exact`] | exact `f64` sum of squares rounded once to `f32`, `f64` products, truncated; also returns the squared length |
//! | [`rotate_xz`] | `x' = (cos * x + sin * z) >> 12`, `z' = (cos * z - sin * x) >> 12` in 64 bits |
//! | [`cross_f32`] | components divided by `0x1000` in `f32`, `f32` cross product, `* 0x1000` truncated |

use crate::Q12;

use glam::IVec3;

/// Returns `floor(sqrt(value))` through an `f64` root; values below 1 give 0.
///
/// The result is exact for values below `2^53`.
pub fn isqrt(value: i64) -> i32 {
    if value <= 0 {
        0
    } else {
        (value as f64).sqrt() as i32
    }
}

/// Returns the length of an integer vector, truncated toward zero.
///
/// The squares sum in 64 bits, so components of any `i32` magnitude do not overflow.
pub fn length(vector: IVec3) -> i32 {
    let [x, y, z] = vector.to_array().map(i64::from);
    isqrt(x * x + y * y + z * z)
}

/// Scales a vector to Q12 length `0x1000` in `f32` and truncates each component.
///
/// The components convert to `f32`, the length is the `f32` root of the
/// `f32` sum of squares, and the scale is `4096.0 / length`. The zero vector
/// gives the zero vector.
pub fn normalize_f32(vector: IVec3) -> IVec3 {
    let [x, y, z] = vector.to_array().map(|value| value as f32);
    let length = (x * x + y * y + z * z).sqrt();
    if length <= 0.0 {
        return IVec3::ZERO;
    }
    let scale = 4096.0 / length;
    IVec3::new((x * scale) as i32, (y * scale) as i32, (z * scale) as i32)
}

/// Scales a vector to Q12 length `0x1000` and returns it with its squared length.
///
/// The squared length is `x² + y² + z²` evaluated exactly in `f64` and
/// rounded once to `f32`; the second return value truncates it to an
/// integer. The scale is the `f32` quotient `4096.0 / length`. Each component
/// is the `f64` product of the component and the scale, truncated toward
/// zero. The sums and products are exact for components of magnitude below
/// `2^24`. The zero vector gives the zero vector and a squared length of 0;
/// squared lengths above `i32::MAX` saturate.
pub fn normalize_exact(vector: IVec3) -> (IVec3, i32) {
    let [x, y, z] = vector.as_vec3().to_array().map(f64::from);
    let squared = (x * x + y * y + z * z) as f32;
    let length = squared.sqrt();
    if length <= 0.0 {
        return (IVec3::ZERO, squared as i32);
    }
    let scale = f64::from(4096.0 / length);
    let lane = |value: f64| (value * scale) as i32;
    (IVec3::new(lane(x), lane(y), lane(z)), squared as i32)
}

/// Returns the Q12 cross product of two Q12 vectors through `f32` factors, truncated toward zero.
///
/// The inputs are `IVec3` or `[i32; 3]` values.
pub fn cross_f32(left: impl Into<IVec3>, right: impl Into<IVec3>) -> IVec3 {
    let (left, right) = (left.into(), right.into());
    let [ax, ay, az] = left.to_array().map(|value| value as f32 / 4096.0);
    let [bx, by, bz] = right.to_array().map(|value| value as f32 / 4096.0);
    IVec3::new(
        ((ay * bz - az * by) * 4096.0) as i32,
        ((az * bx - ax * bz) * 4096.0) as i32,
        ((ax * by - ay * bx) * 4096.0) as i32,
    )
}

/// Turns the point `(x, z)` by the angle with sine `sin` and cosine `cos`.
///
/// Returns `((cos * x + sin * z) >> 12, (cos * z - sin * x) >> 12)`. Each sum
/// evaluates in 64 bits before the shift, so it rounds once toward negative
/// infinity.
pub fn rotate_xz(sin: Q12, cos: Q12, x: i32, z: i32) -> (i32, i32) {
    let (sin, cos, x, z) = (
        i64::from(sin.0),
        i64::from(cos.0),
        i64::from(x),
        i64::from(z),
    );
    (
        ((cos * x + sin * z) >> 12) as i32,
        ((cos * z - sin * x) >> 12) as i32,
    )
}
