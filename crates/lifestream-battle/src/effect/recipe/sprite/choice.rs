//! Defines sprite asset and palette choices sampled at birth.
//!
//! Definitions supply fixed values or static alternatives. Operation start
//! checks list bounds; dependency discovery visits every value. Invocation-owned
//! randomness selects random choices. Cyclic choices use the enclosing emitter's
//! body index without random draws. Bank and palette choices remain independent.

use std::slice;

/// Selects a fixed, random or cyclic value at sprite birth.
///
/// `T` is a bank identity, palette row or source-frame index retained throughout playback.
#[derive(Clone, Debug)]
pub enum SpriteChoice<T: 'static> {
    /// Uses a value without consuming visual randomness.
    Fixed(
        /// Definition-owned value resolved by the asset binding owner.
        T,
    ),
    /// Samples from 1..=256 alternatives, with repeated values supplying weights.
    Random(
        /// Definition-owned alternatives sampled independently for each birth.
        &'static [T],
    ),
    /// Selects alternatives in order using the enclosing emitter's body index.
    Cycle(
        /// Definition-owned alternatives in birth order, with 1..=256 entries.
        &'static [T],
    ),
}

impl<T> SpriteChoice<T> {
    /// Enumerates possible values for dependency discovery and birth sampling.
    pub(crate) fn values(&self) -> &[T] {
        match self {
            Self::Fixed(value) => slice::from_ref(value),
            Self::Random(values) | Self::Cycle(values) => values,
        }
    }
}
