//! Q12 fixed-point vectors.
//!
//! A [`Q12Vec2`] or [`Q12Vec3`] stores a vector whose components are Q12
//! factors, such as a unit direction of length `0x1000`. Scaling it by an
//! integer gives an integer vector:
//!
//! | Form | Rule |
//! | --- | --- |
//! | [`Q12Vec3::scale`] | `(component * value) >> 12` in 64 bits for each component |
//! | [`Q12Vec3::scale_wrapping`] | `component.wrapping_mul(value) >> 12` in 32 bits |
//! | [`Q12Vec3::dot`] | `(x * x' + y * y' + z * z') >> 12` in 64 bits |
//! | [`Q12Vec3::dot_wrapping`] | the same sum with 32-bit wrapping products and additions |
//! | [`Q12Vec3::to_vec3`] | each component divided by 4096 in `f32` |
//! | [`Q12Vec3::from_vec3_trunc`] | each component multiplied by 4096 in `f32`, truncated |

use crate::Q12;

use glam::{IVec2, IVec3, Vec2, Vec3};

/// Two-component vector of Q12 factors, with `0x1000` for 1.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Q12Vec2(pub IVec2);

impl Q12Vec2 {
    /// Converts a float vector, truncating each `component * 4096` toward zero.
    pub fn from_vec2_trunc(vector: Vec2) -> Q12Vec2 {
        Q12Vec2((vector * 4096.0).as_ivec2())
    }

    /// Returns `(component * value) >> 12` for each component, rounded toward negative infinity.
    pub fn scale(self, value: i32) -> IVec2 {
        IVec2::new(Q12(self.0.x).mul(value), Q12(self.0.y).mul(value))
    }

    /// Returns the components as floats: `raw / 4096`.
    pub fn to_vec2(self) -> Vec2 {
        self.0.as_vec2() / 4096.0
    }
}

/// Three-component vector of Q12 factors, with `0x1000` for 1.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Q12Vec3(pub IVec3);

impl Q12Vec3 {
    /// Converts a float vector, truncating each `component * 4096` toward zero.
    pub fn from_vec3_trunc(vector: Vec3) -> Q12Vec3 {
        Q12Vec3((vector * 4096.0).as_ivec3())
    }

    /// Returns `(component * value) >> 12` for each component, rounded toward negative infinity.
    pub fn scale(self, value: i32) -> IVec3 {
        IVec3::new(
            Q12(self.0.x).mul(value),
            Q12(self.0.y).mul(value),
            Q12(self.0.z).mul(value),
        )
    }

    /// Returns `component.wrapping_mul(value) >> 12` for each component in 32 bits.
    pub fn scale_wrapping(self, value: i32) -> IVec3 {
        self.0.wrapping_mul(IVec3::splat(value)) >> 12
    }

    /// Returns the dot product with an integer vector: `(x * x' + y * y' + z * z') >> 12`.
    ///
    /// The sum evaluates in 64 bits, rounds toward negative infinity and is
    /// truncated to `i32`. The other vector is an `IVec3` or `[i32; 3]`.
    pub fn dot(self, other: impl Into<IVec3>) -> i32 {
        let left = self.0.as_i64vec3();
        let right = other.into().as_i64vec3();
        (left.dot(right) >> 12) as i32
    }

    /// Returns the dot product `(x * x' + y * y' + z * z') >> 12` with 32-bit wrapping products and additions.
    pub fn dot_wrapping(self, other: IVec3) -> i32 {
        let product = self.0.wrapping_mul(other);
        product.x.wrapping_add(product.y).wrapping_add(product.z) >> 12
    }

    /// Returns the components as floats: `raw / 4096`.
    pub fn to_vec3(self) -> Vec3 {
        self.0.as_vec3() / 4096.0
    }
}

impl From<[i32; 3]> for Q12Vec3 {
    /// Wraps the components `[x, y, z]`.
    fn from(components: [i32; 3]) -> Q12Vec3 {
        Q12Vec3(IVec3::from_array(components))
    }
}
