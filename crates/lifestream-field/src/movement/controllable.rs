//! Player-controlled entity assignment.

use crate::entity::FieldEntity;
use crate::simulation::FieldSimulation;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::EntityIndex;
use log::warn;

/// A local movement message for `SetControllableEntity`.
#[derive(Message, Debug)]
pub(crate) struct FieldMovementSetControllableMessage {
    /// The FF7 entity index that becomes player-controlled.
    pub entity_index: EntityIndex,
}

/// Applies controllable-entity messages to the matching field entity state.
///
/// Clears `player_controlled` on every field entity first, then sets it on
/// the single entity matching the requested index. This ensures only one
/// entity is player-controlled at a time.
pub(super) fn field_movement_apply_controllable(
    simulation: Res<FieldSimulation>,
    mut controllable_messages: MessageReader<FieldMovementSetControllableMessage>,
    mut field_models: Query<&mut FieldEntity>,
) {
    for message in controllable_messages.read() {
        // Clear the flag on all entities first.
        for mut field_entity in field_models.iter_mut() {
            field_entity.player_controlled = false;
        }

        if let Some(mut field_entity) = simulation
            .entity(&message.entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok())
        {
            field_entity.player_controlled = true;
        } else {
            warn!(
                "Failed to apply SetControllableEntity for FF7 entity {} because no field model is assigned",
                message.entity_index
            );
        }
    }
}
