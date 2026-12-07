//! Fixed-point and angle arithmetic of the original game.
//!
//! The original computes with Q12 fixed-point values, where `0x1000` is 1.0,
//! and with angles of `0x1000` units per turn. Its routines evaluate sines,
//! arctangents and roots with different precision and rounding, and those
//! differences change truncated or rounded results. This crate names each
//! variant, so callers state which routine they reproduce instead of
//! repeating the arithmetic.
//!
//! | Item | Content |
//! | --- | --- |
//! | [`Q12`] | Fixed-point factor and its products with integers and vectors |
//! | [`Q12Vec2`], [`Q12Vec3`] | Vectors of fixed-point factors, such as unit directions |
//! | [`Angle`] | Angle in `0x1000` units per turn, its radians and wrapping |
//! | [`Trig`] | Sine and cosine variants returning [`Q12`] |
//! | [`vector`] | Integer vector lengths, normalization and cross products |
//!
//! The crate has no engine dependency. Vectors are the `glam` types that
//! Bevy re-exports as `bevy::math::IVec2` and `IVec3`.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

mod angle;
mod q12;
mod q12_vec;
mod trig;
pub mod vector;

pub use angle::Angle;
pub use q12::Q12;
pub use q12_vec::{Q12Vec2, Q12Vec3};
pub use trig::Trig;
