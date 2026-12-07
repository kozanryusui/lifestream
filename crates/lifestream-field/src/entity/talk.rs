use super::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::EntityCommand;
use log::warn;

/// Component that stores a field entity's interaction radius.
#[derive(Component, Debug, Clone, Copy)]
pub struct TalkRadius {
    /// The interaction radius in field world units.
    pub radius: f32,
}

/// Applies talk-radius messages after routing.
/// This is also used to mark which entities can be interacted with.
pub(super) fn field_entity_apply_talk_messages(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut talk_messages: MessageReader<FieldScript<EntityCommand>>,
    field_entities: Query<(Entity, &FieldEntity)>,
) {
    for (entity_index, radius) in
        talk_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                EntityCommand::SetTalkRadius { entity, radius } => Some((entity, *radius)),
                _ => None,
            })
    {
        let field_entity = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get(entity).ok())
            .map(|(entity, _)| entity);

        let Some(entity) = field_entity else {
            warn!(
                "Failed to assign FF7 talk radius {} because no field entity matches entity index {}",
                radius, entity_index
            );
            continue;
        };

        commands.entity(entity).insert(TalkRadius { radius });
    }
}
