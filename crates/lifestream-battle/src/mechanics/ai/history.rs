//! Retains actor-local target and attacker history exposed to battle AI.
//!
//! Action dispatch updates these masks before reaction scripts. AI may replace
//! them synchronously; scene teardown removes the history with its actor.

use bevy::prelude::*;

/// Retains actor-lane masks across action and reaction invocations.
#[derive(Component, Default, Clone, Copy)]
pub(crate) struct AiHistory {
    /// Targets selected by the actor's preceding action, in ten-lane bit units.
    pub targets: u16,
    /// Successful non-self attackers supplied before primary reaction dispatch.
    pub successful: u16,
    /// Attacker lanes supplied before a clear-flag secondary reaction.
    pub flag_clear: u16,
    /// Attacker lanes supplied before a set-flag secondary reaction.
    pub flag_set: u16,
}

/// Retains the actor's latest script-requested elemental category.
#[derive(Component)]
pub(crate) struct ElementResponse {
    /// Response category zero through seven; three means normal before a query.
    pub category: u8,
}
