//! Installs converted meshes, materials, and model-owned runtime components.

use super::components::FieldModelMeshEntities;
use super::payload::{FieldModelMesh, FieldModelMeshType};
use super::{FieldModelBuiltMeshes, FieldModelHierarchy, FieldModelLoader};
use crate::model::{eyes, lighting, material::FieldModelMaterial, shine, subobject};
use bevy::{
    camera::{primitives::MeshAabb, visibility::NoFrustumCulling},
    mesh::skinning::SkinnedMesh,
    prelude::*,
};
use lifestream_formats::{fld::ModelData, TEX};
use lifestream_render::model::texture::{image_from_tex, MATERIAL_ALPHA_OPAQUE};
use log::warn;

impl FieldModelLoader<'_, '_, '_> {
    /// Creates Bevy mesh, material, light, and skinned mesh entities from staged mesh data.
    pub(super) fn build_mesh_assets(
        &mut self,
        model: &ModelData,
        hierarchy: &FieldModelHierarchy,
        meshes: Vec<FieldModelMesh>,
        textures: Vec<TEX>,
        closed_eye_textures: eyes::FieldModelClosedEyeTextures,
    ) -> FieldModelBuiltMeshes {
        let mut mesh_entities = Vec::<Entity>::with_capacity(meshes.len());
        let mut eye_slots = [
            Vec::<eyes::FieldModelEyeSlot>::with_capacity(1),
            Vec::<eyes::FieldModelEyeSlot>::with_capacity(1),
        ];

        for (subobject_index, mesh) in meshes.into_iter().enumerate() {
            let Some(joint_entity) = hierarchy.all_joints.get(mesh.joint_index + 5).cloned() else {
                warn!("Model mesh references an absent skeleton joint");
                continue;
            };
            let (material, open_texture) = match mesh.mesh_type {
                FieldModelMeshType::Colored => (
                    FieldModelMaterial::new(AlphaMode::Opaque, MATERIAL_ALPHA_OPAQUE, 0.0, None),
                    None,
                ),
                FieldModelMeshType::Textured {
                    texture_index,
                    alpha_mode,
                    material_alpha,
                    depth_bias,
                } => {
                    let Some(tex) = textures.get(texture_index) else {
                        warn!(
                            "Missing texture index {} for field model {}",
                            texture_index, model.name
                        );
                        continue;
                    };
                    // An invalid texture keeps the mesh untextured, so the model keeps
                    // its shape; the loader has already logged the missing texture.
                    let image = image_from_tex(tex).ok().map(|image| self.images.add(image));
                    (
                        FieldModelMaterial::new(
                            alpha_mode,
                            material_alpha,
                            depth_bias,
                            image.clone(),
                        ),
                        image,
                    )
                }
            };
            // Transparent meshes sort by their transform applied to the mesh's
            // bounds center. The vertices are joint-local, so that point does not
            // follow the drawn part. The offset gives every mesh of the model the
            // animation root as sort point; the depth occluders then draw before
            // all visible parts and hide eyes seen through a transparent head.
            let sort_offset = mesh
                .mesh
                .get_aabb()
                .map_or(Vec3::ZERO, |aabb| -Vec3::from(aabb.center));
            let mesh_handle = self.mesh_assets.add(mesh.mesh);
            let material_handle = self.field_model_materials.add(material);
            let skinned_mesh = SkinnedMesh {
                inverse_bindposes: self
                    .skinned_mesh_inverse_bindposes_assets
                    .add(vec![Mat4::IDENTITY; hierarchy.all_joints.len()]),
                joints: hierarchy.all_joints.clone(),
            };
            let light_mesh = lighting::FieldModelLightMesh::new(
                joint_entity,
                mesh_handle.clone(),
                material_handle.clone(),
                mesh.source_colors,
                mesh.source_positions,
                mesh.model_vertex_indices,
            );
            if let (Some(eye_slot_index), Some(open_texture)) = (mesh.eye_slot_index, open_texture)
            {
                if let Some(slots) = eye_slots.get_mut(eye_slot_index) {
                    slots.push(eyes::FieldModelEyeSlot {
                        material: material_handle.clone(),
                        open_texture,
                        closed_texture: closed_eye_textures
                            .texture_for_slot(eye_slot_index)
                            .cloned(),
                    });
                }
            }
            // The mesh sits below the render gate, so a hidden gate hides it. The
            // joints place the skinned vertices; the mesh transform does not.
            let entity = self
                .commands
                .spawn((
                    Mesh3d(mesh_handle),
                    Transform::from_translation(sort_offset),
                    MeshMaterial3d(material_handle),
                    skinned_mesh,
                    NoFrustumCulling,
                    Visibility::Inherited,
                    subobject::FieldModelSubObject {
                        index: subobject_index,
                        visible: true,
                    },
                    light_mesh,
                ))
                .id();
            if let Some(animation_root) = hierarchy.all_joints.get(4) {
                self.commands.entity(*animation_root).add_child(entity);
            }
            mesh_entities.push(entity);
        }

        FieldModelBuiltMeshes {
            mesh_entities,
            eye_slots,
        }
    }

    /// Inserts root components that depend on collected model render data.
    pub(super) fn insert_root_components(
        &mut self,
        field_name: &str,
        field_model_id: usize,
        model: &ModelData,
        root: Entity,
        built_meshes: FieldModelBuiltMeshes,
        shine_groups: Vec<shine::FieldModelShineGroup>,
    ) {
        let mut root_entity = self.commands.entity(root);
        root_entity.insert((
            eyes::FieldModelEyes::new(built_meshes.eye_slots),
            FieldModelMeshEntities {
                meshes: built_meshes.mesh_entities,
            },
            shine::FieldModelShineGroups {
                groups: shine_groups,
            },
        ));
        if let Some(light_state) =
            lighting::FieldModelLightState::from_model(field_name, field_model_id, model)
        {
            root_entity.insert(light_state);
        } else {
            warn!("Field model {} has invalid light data", model.name);
        }
    }
}
