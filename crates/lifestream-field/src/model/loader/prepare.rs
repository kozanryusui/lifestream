//! Converts loaded model sources into validated buffers before field acceptance.

use super::geometry::build_field_model_mesh;
use super::payload::FieldModelMeshType;
use super::source::load_sources;
use super::{FieldModelPayload, FieldModelRenderObjects};
use crate::model::cast::{skeleton, FieldCast};
use crate::{model::shine, VFS};
use anyhow::{ensure, Context, Result};
use lifestream_formats::{fld::ModelData, FLD};
use lifestream_render::model::{figure::Figure, skeleton::Skeleton};

/// Prepares every required model before the field or scene is replaced.
pub(crate) fn prepare_field_models(
    vfs: &VFS,
    field: &FLD,
    cast: &FieldCast,
) -> Result<Vec<FieldModelPayload>> {
    field
        .models
        .iter()
        .enumerate()
        .map(|(id, model)| prepare_field_model(vfs, model, cast.figure(id)))
        .collect()
}

/// Prepares a model with the skeleton of the figure that draws it.
pub(crate) fn prepare_field_model(
    vfs: &VFS,
    model: &ModelData,
    figure: Option<&'static Figure>,
) -> Result<FieldModelPayload> {
    let sources = load_sources(vfs, model, skeleton(model, figure))?;
    ensure!(
        sources.hrc.joints.len() <= usize::from(u16::MAX) - 5,
        "model {} exceeds skinning joint capacity",
        model.name
    );
    let mut render_objects = FieldModelRenderObjects {
        meshes: Vec::new(),
        textures: Vec::new(),
        shine_groups: Vec::new(),
    };
    let mut part_vertex_base = 0;
    for object in sources.objects {
        let joint = sources
            .hrc
            .joints
            .get(object.joint_index)
            .context("model source joint is absent")?;
        let polygon = object.polygon;
        render_objects
            .shine_groups
            .push(shine::FieldModelShineGroup {
                vertex_count: polygon.vertices.len(),
                polygon_count: polygon.polygons.len(),
            });
        let texture_offset = render_objects.textures.len();
        let eye_material = if joint.name.eq_ignore_ascii_case("head") {
            polygon.materials.iter().position(|material| {
                material
                    .texture
                    .is_some_and(|texture| (texture as usize) < object.textures.len())
            })
        } else {
            None
        };
        render_objects.textures.extend(object.textures);
        for mesh_index in 0..polygon.meshes.len() {
            let mesh = build_field_model_mesh(
                model,
                &polygon,
                mesh_index,
                object.joint_index,
                texture_offset,
                eye_material,
                part_vertex_base,
            )
            .with_context(|| format!("invalid mesh {mesh_index} for model {}", model.name))?;
            if let FieldModelMeshType::Textured { texture_index, .. } = &mesh.mesh_type {
                ensure!(
                    *texture_index < render_objects.textures.len(),
                    "model {} has an invalid texture reference",
                    model.name
                );
            }
            render_objects.meshes.push(mesh);
        }
        part_vertex_base += polygon.vertices.len();
    }
    Ok(FieldModelPayload {
        skeleton: Skeleton::prepare(&sources.hrc, 1.0)?,
        render_objects,
        closed_eyes: sources.closed_eyes,
    })
}
