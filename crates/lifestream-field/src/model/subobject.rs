//! KAWAI sub-object visibility runtime for field models.
//!
//! `KAWAI/0A` addresses renderable model pieces by the flat order produced
//! while loading a field model: HRC joint order, then RSD order within each
//! joint, then P mesh order within each RSD. This module stores that index on
//! each spawned mesh entity and applies script-provided visibility masks.
//!
//! The mask is independent of the script visibility that `VISI` sets: a mesh
//! draws only when both allow it, so a hidden model stays hidden whatever its
//! mask says.

use super::{
    color_effect::FieldModelKawaiLightState, lighting::FieldModelLightState, FieldModelMeshEntities,
};
use crate::animation::FieldScriptVisibility;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{entity::FieldEntity, quirks, vm::FieldVmResource};
use crate::{FieldApply, FieldApplySystems};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCompletionKind, EntityIndex, KawaiCommand, KawaiSubObjectMaskPair,
};
use log::warn;

/// Marks a skinned mesh entity with its KAWAI sub-object index.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct FieldModelSubObject {
    /// Flat render-object index in HRC joint, RSD, and P mesh order.
    pub(super) index: usize,
    /// Whether the KAWAI sub-object mask shows this mesh; set at spawn and by KAWAI reset.
    pub(crate) visible: bool,
}

/// Applies routed sub-object mask commands to field-model mesh visibility.
fn field_model_apply_subobject_mask_messages(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    field_vm: Res<FieldVmResource>,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    field_entities: Query<(
        &FieldEntity,
        &FieldModelMeshEntities,
        Option<&FieldScriptVisibility>,
    )>,
    mut sub_objects: Query<&mut FieldModelSubObject>,
) {
    for (entity_index, pairs) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            KawaiCommand::ApplyEntitySubObjectMask { entity, pairs } => Some((entity, pairs)),
            _ => None,
        })
    {
        let Some((_, mesh_entities, script_visibility)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get(entity).ok())
        else {
            warn!(
                "Sub-object mask target entity {} is not assigned to a field model",
                entity_index
            );
            continue;
        };

        apply_subobject_mask(
            &mut commands,
            &mut sub_objects,
            mesh_entities,
            script_visibility.is_none_or(|visibility| visibility.visible),
            quirks::mtcrl_3::subobject_mask_starts_hidden(field_vm.field_name()),
            pairs,
            entity_index,
        );
    }
}

/// Restores KAWAI-owned model state and reports reset completion to the VM.
fn field_model_apply_kawai_reset_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<(
        Entity,
        &FieldEntity,
        &FieldModelMeshEntities,
        &mut FieldModelLightState,
        Option<&FieldScriptVisibility>,
    )>,
    mut sub_objects: Query<&mut FieldModelSubObject>,
) {
    for entity_index in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            KawaiCommand::ResetEntityKawaiEffects { entity } => Some(entity),
            _ => None,
        })
    {
        let Some((model_entity, _, mesh_entities, mut light_state, script_visibility)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "KAWAI reset target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        commands
            .entity(model_entity)
            .remove::<FieldModelKawaiLightState>();
        light_state.reset_kawai_effects();

        let visibility = if script_visibility.is_none_or(|visibility| visibility.visible) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for mesh_entity in &mesh_entities.meshes {
            if let Ok(mut sub_object) = sub_objects.get_mut(*mesh_entity) {
                sub_object.visible = true;
            }
            commands.entity(*mesh_entity).insert(visibility);
        }

        simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
    }
}

/// Applies visibility pairs to the target model's indexed mesh entities.
///
/// `script_visible` is the model's script visibility; meshes stay hidden while it is false.
fn apply_subobject_mask(
    commands: &mut Commands,
    sub_objects: &mut Query<&mut FieldModelSubObject>,
    mesh_entities: &FieldModelMeshEntities,
    script_visible: bool,
    starts_hidden: bool,
    pairs: &[KawaiSubObjectMaskPair],
    entity_index: &EntityIndex,
) {
    let mut applied = vec![false; pairs.len()];

    for mesh_entity in &mesh_entities.meshes {
        let Ok(mut sub_object) = sub_objects.get_mut(*mesh_entity) else {
            warn!(
                "Sub-object mask skipped mesh without a sub-object index on entity {}",
                entity_index
            );
            continue;
        };

        let mut changed = starts_hidden;
        if starts_hidden {
            sub_object.visible = false;
        }
        for (pair_index, pair) in pairs.iter().enumerate() {
            if sub_object.index != pair.index {
                continue;
            }
            sub_object.visible = pair.visible;
            changed = true;
            if let Some(entry) = applied.get_mut(pair_index) {
                *entry = true;
            }
        }
        if !changed {
            continue;
        }

        let visibility = if script_visible && sub_object.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        commands.entity(*mesh_entity).insert(visibility);
    }

    for (pair_index, pair) in pairs.iter().enumerate() {
        if applied.get(pair_index) == Some(&true) {
            continue;
        }
        warn!(
            "Sub-object mask target index {} was not found on entity {}",
            pair.index, entity_index
        );
    }
}

/// Registers sub-object mask messages and runtime systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FieldApply,
        (
            field_model_apply_subobject_mask_messages,
            field_model_apply_kawai_reset_messages,
        )
            .in_set(FieldApplySystems::Apply),
    );
}
