//! Shared player snapshot helper for trigger evaluation.
//!
//! Trigger systems need the current player-controlled entity's body position,
//! collision radius, and facing angle. This helper centralizes that lookup so
//! static FLD triggers and VM-authored line entities read the same state.

use crate::{body::FieldBody, entity::FieldEntity};

use bevy::prelude::*;

/// Snapshot of the current player-controlled entity for trigger checks.
#[derive(Debug)]
pub(super) struct FieldTriggerPlayerSnapshot {
    /// Bevy entity id of the player-controlled field model root.
    pub(super) entity: Entity,
    /// Player body position in field units.
    pub(super) position: Vec3,
    /// Position the player moved to, or tried to reach when movement was
    /// blocked, this fixed tick, in field units.
    pub(super) movement_target: Vec3,
    /// Whether a blocked input movement tried to move the player this fixed tick.
    pub(super) blocked_attempt: bool,
    /// Player facing angle about the field Z axis in Bevy radians.
    pub(super) facing_angle: Option<f32>,
    /// Squared collision radius in FF7 field world units.
    pub(super) radius_sq: f32,
}

/// Builds the player snapshot from the current player-controlled field model.
pub(super) fn current_player_snapshot<'a, I>(
    field_entities: I,
) -> Option<FieldTriggerPlayerSnapshot>
where
    I: IntoIterator<Item = (Entity, &'a FieldEntity, &'a FieldBody)>,
{
    let (entity, field_entity, body) = field_entities
        .into_iter()
        .find(|(_, field_entity, _)| field_entity.player_controlled)?;

    let (_, _, facing_angle) = body.facing.to_euler(EulerRot::XYZ);

    Some(FieldTriggerPlayerSnapshot {
        entity,
        position: body.position,
        movement_target: body.attempted_position.unwrap_or(body.position),
        blocked_attempt: body.attempted_position.is_some(),
        facing_angle: Some(facing_angle),
        radius_sq: field_entity.collision_radius * field_entity.collision_radius,
    })
}
