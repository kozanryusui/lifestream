use super::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::MovementCommand;
use log::warn;

/// Applies facing-lock changes to the matching [`FieldEntity`].
pub(super) fn field_entity_apply_facing_locked(
    simulation: Res<FieldSimulation>,
    mut messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_entities: Query<&mut FieldEntity>,
) {
    for (entity_index, locked) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MovementCommand::SetEntityRotatableState { entity, locked } => Some((entity, *locked)),
            _ => None,
        })
    {
        if let Some(mut field_entity) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        {
            field_entity.script_facing_locked = locked;
        } else {
            warn!(
                "Failed to set facing_locked={} because no field entity matches entity index {}",
                locked, entity_index
            );
        }
    }
}
