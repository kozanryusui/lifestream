//! Compiles and executes battle AI independently of presentation.
//!
//! [`BattleProgram`] owns script groups and instructions at source byte counters.
//! [`BattleVm`] retains actor scratch and party aliases across bounded invocations.
//! [`host::BattleHost`] supplies synchronous combat access and accepted outputs.
//! Battle orchestration owns invocation timing and combat state.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]
#![forbid(unsafe_code)]

pub mod actor;
pub mod host;
pub mod instruction;
pub mod memory;
mod operations;
pub mod party;
mod program;
mod runtime;
mod side_effects;
mod stack;
mod value;

pub use instruction::ProgramEntry;
pub use program::{decode_instruction, BattleProgram, BattleScript, ScriptKind};
pub use runtime::{BattleVm, Invocation};
