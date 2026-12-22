//! Spawns the transform chain and skeleton joints in source order.
//!
//! Every entity from the model root down to the animation root carries
//! [`Visibility`], so the render gate and the root's visibility reach the mesh
//! entities that [`super::spawn`] places below the animation root.

use super::components::*;
use super::{FieldModelHierarchy, FieldModelLoader, FieldModelRoot};
use crate::{body::FieldBody, movement::rotation::FieldRotationQuatExt, quirks, FieldSceneEntity};
use bevy::prelude::*;
use lifestream_formats::fld::ModelData;
use lifestream_render::model::skeleton::Skeleton;
use lifestream_vm_field::FieldRotation;

/// Fixed rotation-correction angle in radians.
///
/// The value is derived from the two `90.0` degree rotations applied above the
/// animation root. It is separate from [`FieldRotation`] actor facing.
const FIELD_MODEL_ROTATION_CORRECTION_RADIANS: f32 = std::f32::consts::FRAC_PI_2;

/// Native field-coordinate Z offset applied only to rendered field models.
///
/// Field models use `entity_z + display_z - 10` for culling and rendering.
/// Logical roots and camera-follow projection retain the entity position so
/// collision geometry and fixed camera windows stay aligned.
const FIELD_MODEL_RENDER_Z_OFFSET: f32 = -10.0;

/// Raw per-model scale value that represents the full field-model scale range.
const FIELD_MODEL_SCALE_DENOMINATOR: f32 = 4096.0;

/// Native field units represented by a field-model source unit at full scale.
const FIELD_MODEL_BASE_SCALE: f32 = 30.4309;

/// Builds the fixed rotation that maps converted field-model meshes into Bevy world orientation.
///
/// The correction is a Bevy hierarchy artifact that participates in the
/// propagated render basis used by field-model lighting.
fn field_model_rotation_correction() -> Quat {
    let mut transform = Transform::from_rotation(Quat::from_rotation_x(
        FIELD_MODEL_ROTATION_CORRECTION_RADIANS,
    ));
    transform.rotate_z(FIELD_MODEL_ROTATION_CORRECTION_RADIANS);
    transform.rotation
}

/// Builds the Bevy rotation used for raw field-model facing angle `0`.
///
/// The value is the actor-facing offset applied by [`FieldRotationQuatExt`].
/// Field-model lighting receives this offset through the propagated render
/// basis.
fn field_model_default_facing_rotation() -> Quat {
    FieldRotation::from_raw(0).to_quat()
}

impl FieldModelLoader<'_, '_, '_> {
    /// Spawns the model root and the transform chain that carries its facing,
    /// display offset and render gate.
    pub(super) fn spawn_model_root(
        &mut self,
        field_name: &str,
        field_model_id: usize,
        model: &ModelData,
    ) -> FieldModelRoot {
        let render_offset = Vec3::new(0.0, 0.0, FIELD_MODEL_RENDER_Z_OFFSET)
            + quirks::render_offsets::model_render_offset(field_name, field_model_id);
        let display_offset_entity = self
            .commands
            .spawn((
                FieldDisplayOffsetJoint,
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let render_gate = FieldModelRenderGate { field_model_id };
        let render_gate_visibility = if quirks::model_visibility::initially_enabled(
            field_name,
            render_gate.field_model_id,
        ) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let render_gate_entity = self
            .commands
            .spawn((
                render_gate,
                Transform::from_translation(render_offset),
                render_gate_visibility,
            ))
            .id();
        let rotation_entity = self
            .commands
            .spawn((
                FieldModelRotationJoint,
                Transform::from_rotation(field_model_default_facing_rotation()),
                Visibility::Inherited,
            ))
            .id();
        let raw_model_scale = quirks::model_scale::raw_model_scale(field_name, model.scale);
        let model_scale =
            (raw_model_scale as f32 / FIELD_MODEL_SCALE_DENOMINATOR) * FIELD_MODEL_BASE_SCALE;
        let root = self
            .commands
            .spawn((
                FieldSceneEntity::new(),
                FieldModel {
                    id: field_model_id,
                    scale: model_scale,
                },
                FieldModelJoints {
                    display_offset: display_offset_entity,
                    rotation: rotation_entity,
                },
                FieldBody::new(Vec3::ZERO, field_model_default_facing_rotation()),
                Transform::from_translation(Vec3::ZERO),
                Visibility::Hidden,
                FieldModelUnpresented,
            ))
            .id();
        self.commands.entity(root).add_child(display_offset_entity);
        self.commands
            .entity(display_offset_entity)
            .add_child(render_gate_entity);
        self.commands
            .entity(render_gate_entity)
            .add_child(rotation_entity);
        FieldModelRoot {
            entity: root,
            model: FieldModel {
                id: field_model_id,
                scale: model_scale,
            },
            joints: FieldModelJoints {
                display_offset: display_offset_entity,
                rotation: rotation_entity,
            },
        }
    }

    /// Spawns the source-ordered skeleton joints below the rotation joint of a root.
    pub(super) fn spawn_model_hierarchy(
        &mut self,
        root: &FieldModelRoot,
        skeleton: &Skeleton,
    ) -> FieldModelHierarchy {
        let rotation_correction = Transform::from_rotation(field_model_rotation_correction())
            .with_scale(Vec3::splat(root.model.scale));
        let correction_entity = self
            .commands
            .spawn((rotation_correction, Visibility::Inherited))
            .id();
        let animation_root = self
            .commands
            .spawn((
                FieldModelAnimationRootJoint {
                    field_model_id: root.model.id,
                },
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();

        self.commands
            .entity(root.joints.rotation)
            .add_child(correction_entity);
        self.commands
            .entity(correction_entity)
            .add_child(animation_root);

        let mut all_joints = Vec::<Entity>::with_capacity(skeleton.joints.len() + 5);
        all_joints.push(root.entity);
        all_joints.push(root.joints.display_offset);
        all_joints.push(root.joints.rotation);
        all_joints.push(correction_entity);
        all_joints.push(animation_root);

        let bones = skeleton.spawn(self.commands, animation_root);
        for (index, entity) in bones.iter().enumerate() {
            self.commands
                .entity(*entity)
                .insert(FieldModelJoint { index });
        }
        all_joints.extend(bones);

        FieldModelHierarchy { all_joints }
    }
}
