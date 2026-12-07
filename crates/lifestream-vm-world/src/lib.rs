//! Executes world events independently of rendering and engine frame rate.
//!
//! [`WorldProgram`] owns immutable wordcode. [`WorldVm`] owns event contexts and
//! temporary memory; [`host::WorldHost`] owns physical state and asynchronous
//! operation completion. Persistent bytes remain with [`lifestream_state::FF7Memory`].
//!
//! # Usage
//!
//! Compile an event resource with [`WorldProgram::compile`], then retain a
//! [`WorldVm`] and host for the world session. Call [`WorldVm::tick`] once per
//! logical 30 Hz world update, between input and terrain phases. During exit,
//! [`WorldVm::exit_complete`] reports when script continuations have finished.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

pub mod entity;
mod events;
mod execute;
mod expression;
pub mod host;
pub mod model;
pub mod opcode;
pub mod program;
mod scheduler;
mod vm;

pub use program::WorldProgram;
pub use vm::{CaughtChocobo, WorldVm};
