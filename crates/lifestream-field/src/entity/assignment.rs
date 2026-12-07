use super::FieldEntity;
use crate::model::FieldModel;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::EntityCommand;
use log::{trace, warn};

/// Applies field-entity assignment messages after routing.
pub(super) fn field_entity_apply_model_messages(
    mut commands: Commands,
    mut model_messages: MessageReader<FieldScript<EntityCommand>>,
    field_models: Query<(Entity, &FieldModel, Option<&FieldEntity>)>,
) {
    let mut unassigned_field_models = field_models
        .iter()
        .filter(|(_, _, field_entity)| field_entity.is_none())
        .map(|(entity, field_model, _)| (entity, field_model.id))
        .collect::<Vec<_>>();
    unassigned_field_models.sort_by_key(|(_, field_model_id)| *field_model_id);

    let mut next_unassigned_field_models = unassigned_field_models.into_iter();

    for (entity_index, model_id, defaults) in
        model_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                EntityCommand::SetEntityModel {
                    entity,
                    model_id,
                    defaults,
                } => Some((entity, *model_id, defaults)),
                _ => None,
            })
    {
        let Some((entity, field_model_id)) = next_unassigned_field_models.next() else {
            warn!(
                "Failed to assign FF7 entity {} to model {} because all field models already have a field entity",
                entity_index, model_id
            );
            continue;
        };

        commands.entity(entity).insert((
            FieldEntity::new(
                entity_index.clone(),
                field_model_id,
                defaults.collision_radius,
                defaults.movement_speed,
                defaults.default_run_speed,
                defaults.run_speed_threshold,
            ),
            super::TalkRadius {
                radius: defaults.talk_radius,
            },
        ));
        trace!(
            "Assigned FF7 entity {} to field model {} from SetEntityModel model_id={}",
            entity_index,
            field_model_id,
            model_id
        );
    }
}
