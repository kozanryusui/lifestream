//! Owns the interactive world inspection session.
//!
//! Commands mutate explicit feedback or execute whole VM ticks. The host records
//! accepted intent and rejects physical work that the inspector cannot simulate.

mod commands;
mod feedback;
mod host;
mod physical;
mod spatial;

use host::InspectionHost;

use lifestream_state::FF7Memory;
use lifestream_vm_world::{WorldProgram, WorldVm};

/// Retains a VM, its memory owner, and diagnostic host between console commands.
pub(super) struct Session {
    /// Logical interpreter state; faults require a new process/session.
    vm: WorldVm,
    /// Persistent game memory initialized from the kernel resource.
    memory: FF7Memory,
    /// Scalar readback and explicit asynchronous feedback.
    host: InspectionHost,
    /// Successful logical ticks since startup, independent of observations.
    tick: u64,
}

impl Session {
    /// Creates an unticked inspection session with explicit arrival feedback.
    pub(super) fn new(program: WorldProgram, memory: FF7Memory, arrival: i32) -> Self {
        Self {
            vm: WorldVm::new(program),
            memory,
            host: InspectionHost::new(arrival),
            tick: 0,
        }
    }
}
