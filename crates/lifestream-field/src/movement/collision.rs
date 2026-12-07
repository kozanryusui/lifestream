use crate::entity::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::MovementCommand;
use log::{trace, warn};

/// Default solid-state for one field entity.
pub const DEFAULT_FIELD_ENTITY_SOLID_STATE: bool = true;

/// Applies collision-radius messages to the matching field entity state.
pub(super) fn field_movement_apply_collision_radius(
    simulation: Res<FieldSimulation>,
    mut collision_radius_messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_models: Query<&mut FieldEntity>,
) {
    for (entity_index, radius) in
        collision_radius_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetCollisionRadius { entity, radius } => Some((entity, *radius)),
                _ => None,
            })
    {
        let matching_field_model = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok());

        let Some(mut field_entity) = matching_field_model else {
            warn!(
                "Failed to apply SetCollisionRadius for FF7 entity {} because no field model is assigned",
                entity_index
            );
            continue;
        };

        field_entity.collision_radius = radius;
        trace!(
            "Set collision radius of FF7 entity {} to {}",
            entity_index,
            radius
        );
    }
}

/// Applies solid-state messages to the matching field entity state.
pub(super) fn field_movement_apply_solid_state(
    simulation: Res<FieldSimulation>,
    mut solid_messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_models: Query<&mut FieldEntity>,
) {
    for (entity_index, solid) in
        solid_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetEntitySolid { entity, solid } => Some((entity, *solid)),
                _ => None,
            })
    {
        let matching_field_model = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok());

        let Some(mut field_entity) = matching_field_model else {
            warn!(
                "Failed to apply SetEntitySolid for FF7 entity {} because no field model is assigned",
                entity_index
            );
            continue;
        };

        field_entity.solid = solid;
        trace!("Set solidity of FF7 entity {} to {}", entity_index, solid);
    }
}
