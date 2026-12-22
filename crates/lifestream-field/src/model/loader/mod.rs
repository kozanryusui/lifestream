//! Prepares field-model assets before scene mutation and spawns validated models.
//!
//! Source loading, geometry conversion, hierarchy construction, and asset
//! installation have private implementations. Runtime components remain exported
//! through this module. Model axes convert to Bevy mesh-local (x, -y, -z).

mod components;
mod geometry;
mod hierarchy;
mod payload;
mod prepare;
mod source;
mod spawn;
mod texture;

pub(crate) use components::FieldModelRenderGate;
pub use components::{
    FieldDisplayOffsetJoint, FieldModel, FieldModelAnimationRootJoint, FieldModelJoint,
    FieldModelJoints, FieldModelMeshEntities, FieldModelRotationJoint, FieldModelUnpresented,
};
pub(crate) use prepare::{prepare_field_model, prepare_field_models};

use self::payload::FieldModelMesh;
use super::{eyes, lighting, material::FieldModelMaterial, shine};
use crate::{quirks, Field};
use bevy::{mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};
use lifestream_formats::{fld::ModelData, TEX};
use lifestream_render::model::{skeleton::Skeleton, texture::image_from_tex};
use log::warn;
use std::mem;

/// Owns a skeleton and validated render buffers before entities exist.
pub(crate) struct FieldModelPayload {
    /// Validated hierarchy in source joint order and unscaled model units.
    skeleton: Skeleton,
    /// Converted mesh buffers and resolved texture slots.
    render_objects: FieldModelRenderObjects,
    /// Optional closed-eye texture pixels in eye-slot order.
    closed_eyes: [Option<TEX>; 2],
}

/// Holds the spawned entities that make up a field-model skeleton.
struct FieldModelHierarchy {
    /// Entities passed to [`bevy::mesh::skinning::SkinnedMesh`] in hierarchy order.
    all_joints: Vec<Entity>,
}

/// Identifies a spawned model root and the joints between it and the skeleton.
pub(super) struct FieldModelRoot {
    /// Root entity that owns logical field position and root model components.
    pub(super) entity: Entity,
    /// Model identity and scale on the root.
    pub(super) model: FieldModel,
    /// Joints above the skeleton.
    pub(super) joints: FieldModelJoints,
}

/// Stores render data collected from all RSD/P files before Bevy assets are built.
struct FieldModelRenderObjects {
    /// Mesh payloads grouped by source P mesh and material state.
    meshes: Vec<FieldModelMesh>,
    /// TEX payloads loaded in RSD order.
    textures: Vec<TEX>,
    /// Geometry group counts used by KAWAI/0D SHINE preset selection.
    shine_groups: Vec<shine::FieldModelShineGroup>,
}

/// Stores Bevy entities and eye materials created from staged render objects.
struct FieldModelBuiltMeshes {
    /// Skinned mesh entities spawned for the field-model root.
    mesh_entities: Vec<Entity>,
    /// Open and closed texture handles for the first two eye texture material slots.
    eye_slots: [Vec<eyes::FieldModelEyeSlot>; 2],
}

/// Owns the Bevy resources needed while loading field-model assets.
pub(super) struct FieldModelLoader<'a, 'w, 's> {
    /// Command queue used to spawn model roots, joints, and mesh entities.
    pub(super) commands: &'a mut Commands<'w, 's>,
    /// Mesh asset storage that receives generated skinned meshes.
    pub(super) mesh_assets: &'a mut Assets<Mesh>,
    /// Visible material asset storage that receives field-model materials.
    pub(super) field_model_materials: &'a mut Assets<FieldModelMaterial>,
    /// Image asset storage that receives decoded TEX images.
    pub(super) images: &'a mut Assets<Image>,
    /// Inverse-bind-pose asset storage used by [`bevy::mesh::skinning::SkinnedMesh`] components.
    pub(super) skinned_mesh_inverse_bindposes_assets: &'a mut Assets<SkinnedMeshInverseBindposes>,
}

impl FieldModelLoader<'_, '_, '_> {
    /// Spawns a model payload and installs runtime state on its root.
    fn spawn_model(
        &mut self,
        field_name: &str,
        field_model_id: usize,
        model: &ModelData,
        payload: FieldModelPayload,
    ) {
        let root = self.spawn_model_root(field_name, field_model_id, model);
        match lighting::FieldModelLightState::from_model(field_name, field_model_id, model) {
            Some(light_state) => {
                self.commands.entity(root.entity).insert(light_state);
            }
            None => warn!("Field model {} has invalid light data", model.name),
        }
        self.spawn_skeleton(&root, model, payload);
    }

    /// Spawns the skeleton and meshes of a payload below a root without them.
    ///
    /// Returns the animation root and the skeleton joints in source order.
    pub(super) fn spawn_skeleton(
        &mut self,
        root: &FieldModelRoot,
        model: &ModelData,
        payload: FieldModelPayload,
    ) -> Vec<Entity> {
        let [first, second] = payload.closed_eyes.map(|texture| {
            texture.and_then(|texture| {
                image_from_tex(&texture)
                    .ok()
                    .map(|image| self.images.add(image))
            })
        });
        let closed_eye_textures = eyes::FieldModelClosedEyeTextures { first, second };
        let hierarchy = self.spawn_model_hierarchy(root, &payload.skeleton);
        for (joint_index, joint) in payload.skeleton.joints.iter().enumerate() {
            if payload
                .render_objects
                .meshes
                .iter()
                .any(|mesh| mesh.joint_index == joint_index)
            {
                if let Some(entity) = hierarchy.all_joints.get(joint_index + 5) {
                    self.commands.entity(*entity).insert(
                        quirks::water_splash::FieldModelWaterSplashEmitter {
                            bone_length: joint.length,
                        },
                    );
                }
            }
        }
        let built = self.build_mesh_assets(
            model,
            &hierarchy,
            payload.render_objects.meshes,
            payload.render_objects.textures,
            closed_eye_textures,
        );
        self.insert_root_components(root.entity, built, payload.render_objects.shine_groups);
        hierarchy.all_joints.into_iter().skip(4).collect()
    }
}

/// Spawns validated model payloads during content loading before runtime model setup.
pub(super) fn field_models_load(
    mut commands: Commands,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut field_model_materials: ResMut<Assets<FieldModelMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut inverse_bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut field: ResMut<Field>,
) {
    let mut loader = FieldModelLoader {
        commands: &mut commands,
        mesh_assets: &mut mesh_assets,
        field_model_materials: &mut field_model_materials,
        images: &mut images,
        skinned_mesh_inverse_bindposes_assets: &mut inverse_bindposes,
    };
    let payloads = mem::take(&mut field.models);
    for (field_model_id, (model, payload)) in field.fld.models.iter().zip(payloads).enumerate() {
        loader.spawn_model(&field.fld.name, field_model_id, model, payload);
    }
}

/// Releases unconsumed model buffers after destination initialization fails.
pub(super) fn field_models_discard(field: Option<ResMut<Field>>) {
    if let Some(mut field) = field {
        field.models.clear();
    }
}
