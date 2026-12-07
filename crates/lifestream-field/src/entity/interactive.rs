//! Model-entity interaction state.
//!
//! This module applies VM-authored model talk enable changes to assigned field
//! entities.

use super::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::EntityCommand;
use log::warn;

/// Applies model interactability changes from script commands.
///
/// Runs during script command application. The value stays authoritative until a
/// later model-interaction or party-control command changes the same entity.
pub(super) fn field_entity_apply_interactive(
    simulation: Res<FieldSimulation>,
    mut interactive_messages: MessageReader<FieldScript<EntityCommand>>,
    mut field_entities: Query<&mut FieldEntity>,
) {
    for (entity_index, interactive) in
        interactive_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                EntityCommand::SetModelInteractive {
                    entity,
                    interactive,
                } => Some((entity, *interactive)),
                _ => None,
            })
    {
        if let Some(mut field_entity) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        {
            field_entity.interactive = interactive;
        } else {
            warn!(
                "Failed to set model interactive={} because no field entity matches entity index {}",
                interactive, entity_index
            );
        }
    }
}
