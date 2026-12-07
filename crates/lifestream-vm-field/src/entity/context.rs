//! Per-priority script execution context.

use super::index::EntityIndex;
use crate::script::ScriptIndex;
use crate::wait_condition::WaitCondition;

/// Script execution state for a priority context.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ScriptExecutionContext {
    /// Currently active script slot.
    pub(super) current_script: Option<ScriptIndex>,
    /// Current program counter.
    pub(super) current_pc: Option<usize>,
    /// Active wait condition for this context.
    pub(super) wait: Option<WaitCondition>,
    /// Requester entity for remote `REQ*`-started scripts.
    pub(super) remote_requester_entity: Option<EntityIndex>,
}

impl ScriptExecutionContext {
    /// Returns the current script slot for this priority.
    pub(crate) fn current_script(&self) -> Option<ScriptIndex> {
        self.current_script
    }

    /// Returns the current opcode index for this priority.
    pub(crate) fn current_pc(&self) -> Option<usize> {
        self.current_pc
    }

    /// Returns the wait condition blocking this priority.
    pub(crate) fn wait(&self) -> Option<&WaitCondition> {
        self.wait.as_ref()
    }

    /// Returns the entity that requested this priority through a remote request.
    pub(crate) fn remote_requester_entity(&self) -> Option<&EntityIndex> {
        self.remote_requester_entity.as_ref()
    }

    /// Clears all runtime execution state for this context.
    pub(super) fn clear(&mut self) {
        self.current_script = None;
        self.current_pc = None;
        self.wait = None;
        self.remote_requester_entity = None;
    }
}
