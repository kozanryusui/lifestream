//! Resolves field model texture slots and material settings.

use super::payload::FieldModelMeshType;
use bevy::prelude::*;
use lifestream_formats::{fld::ModelData, P};
use lifestream_render::model::texture::{blend, MATERIAL_ALPHA_OPAQUE};
use log::warn;

/// Builds the texture metadata for a textured P mesh group.
pub(super) fn build_textured_mesh_type(
    model: &ModelData,
    p: &P,
    mesh_index: usize,
    current_texture_offset: usize,
) -> Option<FieldModelMeshType> {
    let Some(mesh) = p.meshes.get(mesh_index) else {
        warn!("Missing mesh {} for field model {}", mesh_index, model.name);
        return None;
    };
    let Some(texture) = mesh.texture else {
        warn!(
            "Mesh {} of field model {} has no texture",
            mesh_index, model.name
        );
        return None;
    };
    let local_texture_index = texture as usize;
    let Some(material) = p.materials.get(mesh_index) else {
        warn!(
            "Missing material {} for field model {}",
            mesh_index, model.name
        );
        return None;
    };
    let (alpha_mode, material_alpha, depth_bias) =
        blend(&material.blend_mode).unwrap_or_else(|| {
            warn!("Inverse-source additive field-model blend mode is not implemented");
            (AlphaMode::Add, MATERIAL_ALPHA_OPAQUE, 0.0)
        });

    Some(FieldModelMeshType::Textured {
        texture_index: local_texture_index + current_texture_offset,
        alpha_mode,
        material_alpha,
        depth_bias,
    })
}
