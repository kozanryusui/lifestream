//! Field-model debug snapshots are collected here.
//!
//! The module reads model-owned runtime components and converts them into
//! display-ready values. The debug UI consumes these snapshots without
//! retaining ECS references across frames.

use crate::{
    animation::FieldAnimationState,
    body::FieldBody,
    entity::FieldEntity,
    model::{
        animation::FieldModelAnimationList, FieldDisplayOffsetJoint, FieldModel,
        FieldModelAnimationRootJoint, FieldModelJoints, FieldModelMeshEntities,
        FieldModelRotationJoint,
    },
    movement::{rotation::FieldRotationQuatExt, FieldMovement, FieldMovementController},
};

use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_vm_field::{EntityIndex, FieldRotation};

use super::format::{animation_lines, bool_label, movement_label, vector_label, visibility_label};

/// Display-ready runtime state for a field entity with an assigned model.
#[derive(Debug, Clone)]
pub(super) struct ModelEntityDebugSnapshot {
    /// VM entity token that owns the assigned model.
    pub(super) entity: EntityIndex,
    /// Field-local model slot in model-list units.
    pub(super) model_id: usize,
    /// Information lines rendered for this model in the debug panel.
    pub(super) lines: Vec<String>,
}

/// Read-only ECS access used to collect field-model debug snapshots.
#[derive(SystemParam)]
pub(super) struct ModelEntitySnapshotQueries<'w, 's> {
    /// Assigned field-model roots and their model-owned runtime components.
    models: Query<
        'w,
        's,
        (
            &'static FieldEntity,
            &'static FieldBody,
            &'static FieldModel,
            &'static FieldModelJoints,
            &'static FieldModelMeshEntities,
            &'static Transform,
            &'static GlobalTransform,
            Option<&'static FieldMovement>,
            Option<&'static FieldMovementController>,
            Option<&'static FieldAnimationState>,
            Option<&'static AnimationPlayer>,
            Option<&'static FieldModelAnimationList>,
        ),
    >,
    /// Display-offset joint transforms in field world units.
    offsets: Query<
        'w,
        's,
        (&'static Transform, &'static GlobalTransform),
        With<FieldDisplayOffsetJoint>,
    >,
    /// Facing-joint transforms in Bevy quaternion space.
    rotations: Query<'w, 's, &'static Transform, With<FieldModelRotationJoint>>,
    /// Animation-root transforms after root-motion sampling.
    animation_roots: Query<
        'w,
        's,
        (
            &'static FieldModelAnimationRootJoint,
            &'static Transform,
            &'static GlobalTransform,
        ),
    >,
    /// Visibility state attached to rendered model subobjects.
    mesh_visibility: Query<'w, 's, &'static Visibility>,
}

impl ModelEntitySnapshotQueries<'_, '_> {
    /// Collects assigned field models in ascending model-slot order.
    pub(super) fn collect(&self) -> Vec<ModelEntityDebugSnapshot> {
        let mut snapshots = self
            .models
            .iter()
            .map(
                |(
                    field_entity,
                    body,
                    model,
                    joints,
                    meshes,
                    transform,
                    global_transform,
                    movement,
                    controller,
                    animation_state,
                    animation_player,
                    animation_list,
                )| {
                    let mut lines = vec![format!(
                        "{} model {}",
                        field_entity.entity_index.name(),
                        model.id
                    )];
                    lines.push(format!("root L {}", vector_label(transform.translation)));
                    lines.push(format!(
                        "root G {}",
                        vector_label(global_transform.translation())
                    ));
                    if let Ok((offset, global_offset)) = self.offsets.get(joints.display_offset) {
                        lines.push(format!("ofst L {}", vector_label(offset.translation)));
                        lines.push(format!(
                            "ofst G {}",
                            vector_label(global_offset.translation())
                        ));
                    } else {
                        lines.push("ofst <missing>".to_string());
                    }
                    if let Ok(rotation) = self.rotations.get(joints.rotation) {
                        let facing = FieldRotation::from_quat(&rotation.rotation);
                        lines.push(format!("facing {} raw", facing.raw()));
                    }
                    if let Some((_, animation_root, global_animation_root)) = self
                        .animation_roots
                        .iter()
                        .find(|(root, _, _)| root.field_model_id == model.id)
                    {
                        lines.push(format!(
                            "anim root L {}",
                            vector_label(animation_root.translation)
                        ));
                        lines.push(format!(
                            "anim root G {}",
                            vector_label(global_animation_root.translation())
                        ));
                    }
                    let walkmesh = body
                        .walkmesh
                        .as_ref()
                        .map(|walkmesh| format!("{:?}", walkmesh))
                        .unwrap_or_else(|| "--".to_string());
                    lines.push(format!(
                        "scale {:.3} wm {} visible {}",
                        model.scale,
                        walkmesh,
                        visibility_label(meshes, &self.mesh_visibility)
                    ));
                    lines.push(format!(
                        "solid {} player {} interactive {}",
                        bool_label(field_entity.solid),
                        bool_label(field_entity.player_controlled),
                        bool_label(field_entity.interactive)
                    ));
                    lines.push(movement_label(movement, controller));
                    lines.extend(animation_lines(
                        animation_state,
                        animation_player,
                        animation_list,
                    ));
                    ModelEntityDebugSnapshot {
                        entity: field_entity.entity_index.clone(),
                        model_id: model.id,
                        lines,
                    }
                },
            )
            .collect::<Vec<_>>();
        snapshots.sort_by_key(|snapshot| snapshot.model_id);
        snapshots
    }
}
