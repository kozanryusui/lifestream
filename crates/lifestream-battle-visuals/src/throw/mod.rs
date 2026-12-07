//! Groups the Throw command's weapon-model effects and the Coin scatter.
//!
//! Throw selectors are weapon indices: the thrown item's identity minus `0x80`.
//! Each selector chooses a model family, a model and a motion.

mod coin;
mod weapon;

/// Supplies the Coin script.
pub(crate) use coin::COIN;
/// Resolves a Throw selector to its weapon script.
pub(crate) use weapon::script;
