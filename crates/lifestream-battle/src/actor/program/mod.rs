//! Executes actor instruction streams on the fixed battle clock.
//!
//! Actor placements own invocation cursors and waits. Scene catalogs own program
//! arenas and motion banks. Execution applies placement and selects finite motion
//! tracks. Recovery logs failed invocations and releases their completion holds.
//! Effect and presentation operations require their runtime
//! owners before they can execute.

mod abort;
pub(super) mod binding;
mod internal;
mod runtime;
pub(crate) mod state;
pub(super) mod step;

pub(crate) use abort::abort;
pub(crate) use runtime::{advance, clear_child_starts, start};
pub(crate) use state::{
    ActorProgram, ActorReleased, AnimationBinding, ChildStreams, ProgramId, ProgramPhase,
    ProgramState, ReleaseLevel, WaitPreset,
};
