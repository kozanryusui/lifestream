//! Script banks, game clocks, and field-host runtime state live here.
//!
//! Bank addressing and temporary-state resets operate on [`crate::FF7Memory`].
//! Hosts advance clocks and provide field and battle outcomes.

pub(crate) mod bank;
pub(crate) mod clock;
pub(crate) mod countdown;
pub(crate) mod guard;
pub(crate) mod minigame;
pub(crate) mod runtime;
pub(crate) mod variables;
