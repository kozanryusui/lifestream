//! Movement solver runtime context.
//!
//! The movement system builds this context from the current field entity and
//! control state before entering the solver. The context owns retry limits and
//! player-specific entity collision behavior that the retry loop must preserve.

use crate::{entity::FieldEntity, input::FieldInputStatus};

/// Maximum candidate probe sets for normal movement.
/// Unit is probe sets per movement request.
const NORMAL_RETRY_LIMIT: usize = 16;
/// Maximum candidate probe sets for player input while the line-trigger slip latch is active.
/// Unit is probe sets per movement request.
const PLAYER_LINE_COLLISION_RETRY_LIMIT: usize = 2;

/// Movement context that controls player-specific entity collision behavior.
pub(in crate::movement) enum MovementSolverContext {
    /// Direct player input movement.
    PlayerInput,
    /// Scripted movement of the player entity while user movement is enabled.
    PlayerEntityScriptedUserControlEnabled,
    /// Scripted movement of the player entity while user movement is disabled.
    PlayerEntityScriptedUserControlDisabled,
    /// Scripted movement of a non-player entity.
    NonPlayer,
}

impl MovementSolverContext {
    /// Builds the movement context for the current solver call.
    pub(in crate::movement) fn from_runtime_state(
        field_entity: &FieldEntity,
        scripted: bool,
        input_status: &FieldInputStatus,
    ) -> Self {
        if !field_entity.player_controlled {
            return Self::NonPlayer;
        }

        if !scripted {
            return Self::PlayerInput;
        }

        if input_status.movement_control_enabled() {
            Self::PlayerEntityScriptedUserControlEnabled
        } else {
            Self::PlayerEntityScriptedUserControlDisabled
        }
    }

    /// Returns whether entity collision must stop without retry steering.
    pub(super) fn hard_stops_on_entity_collision(&self) -> bool {
        matches!(
            self,
            Self::PlayerInput | Self::PlayerEntityScriptedUserControlEnabled
        )
    }

    /// Returns whether forward wall blocks may steer the next retry.
    pub(super) fn steers_from_forward_wall_block(&self) -> bool {
        !matches!(self, Self::PlayerInput)
    }

    /// Returns whether an accepted retry may refine the step along the blocking wall.
    ///
    /// Scripted movement keeps the steered retry step. A wall-tangent step can
    /// stop it outside the arrival range of its target: field `zcoal_3`,
    /// entity 11 runs `SPLIT`, and Vincent then stops 10 units from
    /// `(-35, 391)` and never arrives.
    pub(super) fn refines_wall_slides(&self) -> bool {
        matches!(self, Self::PlayerInput)
    }

    /// Returns the retry limit for this movement context.
    pub(super) fn retry_limit(&self, slip_active: bool) -> usize {
        if matches!(self, Self::PlayerInput) && slip_active {
            PLAYER_LINE_COLLISION_RETRY_LIMIT
        } else {
            NORMAL_RETRY_LIMIT
        }
    }
}
