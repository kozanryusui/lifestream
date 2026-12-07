//! Schedules battle AI over actor-owned combat values.
//!
//! Immutable arenas are prepared before scene entry. The scene owns VM scratch,
//! script globals and accepted outputs; host operations borrow live ECS values.
//! Scene teardown releases the programs and invocation state.

pub(crate) mod admit;
pub(crate) mod catalog;
pub(crate) mod command;
mod context;
pub(crate) mod end;
pub(crate) mod formation;
pub(crate) mod globals;
pub(crate) mod history;
pub(crate) mod hook;
pub(crate) mod host;
pub(crate) mod output;
pub(crate) mod react;
pub(crate) mod recovery;
pub(crate) mod runtime;
pub(crate) mod spawn;
pub(crate) mod status;
pub(crate) mod turn;
