//! Draws the original's random values from the visual random stream.
//!
//! The original draws 15-bit values (`0..0x8000`) and reduces them with a
//! remainder. [`rand_mod`] keeps that reduction, so its small bias toward low
//! results matches the original. Definitions that only need a uniform range
//! use `random_range` directly.

use rand::{rngs::SmallRng, RngExt};

/// Draws a 15-bit value in `0..0x8000`, as the original's random function returns.
pub(crate) fn rand15(random: &mut SmallRng) -> i32 {
    random.random_range(0..0x8000)
}

/// Draws `rand15() % modulus`, the original's reduction to `0..|modulus|`.
///
/// The draw is never negative, so a negative modulus reduces like its
/// magnitude. A modulus of zero returns 0, because the original never divides by it.
pub(crate) fn rand_mod(random: &mut SmallRng, modulus: i32) -> i32 {
    rand15(random).checked_rem(modulus).unwrap_or(0)
}

/// Draws `rand15() % modulus - modulus / 2`, a value centered on zero.
pub(crate) fn centered(random: &mut SmallRng, modulus: i32) -> i32 {
    rand_mod(random, modulus) - modulus / 2
}
