use crate::entity::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::MovementCommand;
use log::{trace, warn};

/// Applies movement-speed messages to the matching field entity state.
pub(super) fn field_movement_apply_speed(
    simulation: Res<FieldSimulation>,
    mut speed_messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_models: Query<&mut FieldEntity>,
) {
    for (entity_index, speed) in
        speed_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetMovementSpeed { entity, speed } => Some((entity, *speed)),
                _ => None,
            })
    {
        let matching_field_model = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok());

        let Some(mut field_entity) = matching_field_model else {
            warn!(
                "Failed to apply SetMovementSpeed for FF7 entity {} because no field model is assigned",
                entity_index
            );
            continue;
        };

        field_entity.movement_speed = speed;
        trace!(
            "Set movement speed of FF7 entity {} to {}",
            entity_index,
            speed
        );
    }
}
