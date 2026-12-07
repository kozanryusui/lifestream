//! Entity operation-control commands.

use crate::entity::EntityIndex;

/// Entity-scoped operation kind that script preemption cancels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityOperationKind {
    /// Movement-state operation using runtime state 1 or 3.
    Movement,
    /// Ladder-climb operation using runtime states 4 or 5.
    Ladder,
}

/// Cancels an entity-scoped operation owned by a lower-priority script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationCommand {
    /// Cancel an operation while a higher-priority script preempts its wait.
    CancelEntityOperation {
        /// Entity whose operation should cancel.
        entity: EntityIndex,
        /// Operation kind to cancel.
        kind: EntityOperationKind,
    },
}
