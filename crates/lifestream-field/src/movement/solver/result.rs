//! Movement solver result types and result construction helpers.

use crate::{
    map::walkmesh::{WalkmeshID, WalkmeshTriangle},
    movement::diagnostics::FieldMovementProbe,
};

use super::{projection::flatten_facing_direction, BlockedWalkmeshBorder};

use bevy::prelude::*;
use lifestream_vm_field::EntityIndex;

/// A resolved movement step for the current frame.
pub(in crate::movement) struct ResolvedMovement {
    /// The requested movement direction projected onto the final walkmesh plane.
    pub(in crate::movement) direction: Vec3,
    /// The final accepted target position for the frame.
    pub(in crate::movement) position: Vec3,
    /// Walkmesh triangle that owns [`ResolvedMovement::position`].
    pub(in crate::movement) walkmesh_id: WalkmeshID,
    /// The flattened direction used to derive the final yaw rotation.
    facing_direction: Vec3,
}

impl ResolvedMovement {
    /// Returns the facing rotation for the resolved movement direction.
    pub(in crate::movement) fn rotation(&self) -> Quat {
        Quat::from_rotation_z(self.facing_direction.y.atan2(self.facing_direction.x))
    }
}

/// The full result of a movement attempt including collision metadata.
pub(in crate::movement) struct MovementAttemptResult {
    /// The resolved movement outcome.
    pub(in crate::movement) resolution: MovementResolution,
    /// The walkmesh border that blocked movement, if any. Used for debug rendering.
    pub(in crate::movement) blocked_border: Option<BlockedWalkmeshBorder>,
    /// The [`EntityIndex`] values collided with by player probes.
    pub(in crate::movement) entity_contacts: Vec<EntityIndex>,
    /// Probe positions tested while resolving this movement attempt.
    pub(in crate::movement) debug_probes: Vec<FieldMovementProbe>,
}

impl MovementAttemptResult {
    /// Returns a no-progress result for invalid or unresolvable input.
    pub(super) fn invalid_parameters() -> Self {
        Self::blocked(None, Vec::new(), None, None, None, Vec::new())
    }

    /// Returns a movement result for an accepted solver endpoint.
    pub(super) fn moved(
        resolved_movement: ResolvedMovement,
        entity_contacts: Vec<EntityIndex>,
        debug_probes: Vec<FieldMovementProbe>,
    ) -> Self {
        Self {
            resolution: MovementResolution::Moved(resolved_movement),
            blocked_border: None,
            entity_contacts,
            debug_probes,
        }
    }

    /// Returns a blocked result with the supplied stop metadata.
    pub(super) fn blocked(
        blocked_border: Option<BlockedWalkmeshBorder>,
        entity_contacts: Vec<EntityIndex>,
        facing_direction: Option<Vec3>,
        walkmesh_id: Option<WalkmeshID>,
        attempted_position: Option<Vec3>,
        debug_probes: Vec<FieldMovementProbe>,
    ) -> Self {
        Self {
            resolution: MovementResolution::Blocked {
                facing_direction,
                walkmesh_id,
                attempted_position,
            },
            blocked_border,
            entity_contacts,
            debug_probes,
        }
    }

    /// Returns a blocked result for an entity collision.
    pub(super) fn blocked_by_entity(
        _entity_index: EntityIndex,
        blocked_border: Option<BlockedWalkmeshBorder>,
        entity_contacts: Vec<EntityIndex>,
        facing_direction: Option<Vec3>,
        walkmesh_id: Option<WalkmeshID>,
        attempted_position: Option<Vec3>,
        debug_probes: Vec<FieldMovementProbe>,
    ) -> Self {
        Self::blocked(
            blocked_border,
            entity_contacts,
            facing_direction,
            walkmesh_id,
            attempted_position,
            debug_probes,
        )
    }
}

/// The outcome of attempting to resolve a field-model movement request.
pub(in crate::movement) enum MovementResolution {
    /// The movement request produced a new position.
    Moved(ResolvedMovement),
    /// The movement request was blocked, but may still provide facing and walkmesh state.
    Blocked {
        /// The facing direction resolved before the movement was blocked.
        facing_direction: Option<Vec3>,
        /// Walkmesh triangle reached by the final center traversal, if that traversal accepted.
        walkmesh_id: Option<WalkmeshID>,
        /// Center candidate of the last retry in field world units; `None` when no retry ran.
        ///
        /// Player line and exit crossings test this position, so a wall that
        /// stops the player does not stop a crossing.
        attempted_position: Option<Vec3>,
    },
}

/// Reason a movement attempt stopped before consuming its requested distance.
#[derive(Debug, Clone, Copy)]
pub(in crate::movement) enum MovementBlockReason {
    /// A walkmesh border stopped the attempt.
    Wall,
    /// A solid field entity stopped the attempt.
    Entity,
    /// The solver could not make progress for the requested movement.
    NoProgress,
}

/// Builds a resolved movement with a yaw-facing direction in flat-ground space.
pub(super) fn build_resolved_movement(
    direction: Vec3,
    position: Vec3,
    facing_direction: Vec3,
    current_triangle: &WalkmeshTriangle,
) -> ResolvedMovement {
    ResolvedMovement {
        direction,
        position,
        walkmesh_id: current_triangle.id,
        facing_direction: flatten_facing_direction(&facing_direction, current_triangle),
    }
}
