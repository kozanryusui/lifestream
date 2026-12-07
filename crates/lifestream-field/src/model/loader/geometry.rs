//! Adds field skinning, SHINE inputs, and eye identity to converted geometry.
//!
//! Field preparation owns skin indices and effect inputs. [`Geometry`] supplies
//! the source-ordered positions, normals, colors, UVs, and triangle mesh.

use super::payload::{FieldModelMesh, FieldModelMeshType};
use super::texture::build_textured_mesh_type;
use crate::model::material::{
    FIELD_MODEL_ATTRIBUTE_SHINE_CENTER, FIELD_MODEL_ATTRIBUTE_SHINE_NORMAL,
};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use lifestream_formats::{fld::ModelData, P};
use lifestream_render::model::geometry::Geometry;
use log::warn;

/// Builds a field part with source-ordered skin indices and effect inputs.
///
/// `part_vertex_base` is the number of P-file vertices of the model's earlier
/// parts in HRC order; it offsets the model vertex indices of this part.
pub(super) fn build_field_model_mesh(
    model: &ModelData,
    p: &P,
    mesh_index: usize,
    joint_index: usize,
    current_texture_offset: usize,
    eye_material_start_index: Option<usize>,
    part_vertex_base: usize,
) -> Option<FieldModelMesh> {
    let geometry = match Geometry::prepare(p, mesh_index, 1.0) {
        Ok(geometry) => geometry,
        Err(error) => {
            warn!("Invalid geometry for field model {}: {error:#}", model.name);
            return None;
        }
    };
    let mut mesh = geometry.mesh().ok()?;
    let count = geometry.positions.len();
    // The expanded mesh holds three vertices per polygon in reversed corner
    // order, so the P-file vertex of each one follows the same walk.
    let group = p.meshes.get(mesh_index)?;
    let start = group.polygon_start_index as usize;
    let polygons = p
        .polygons
        .get(start..start.checked_add(group.polygon_count as usize)?)?;
    let model_vertex_indices = polygons
        .iter()
        .flat_map(|polygon| polygon.vertex_indices.iter().rev())
        .map(|&vertex| part_vertex_base + group.vertex_start_index as usize + usize::from(vertex))
        .collect::<Vec<_>>();
    if model_vertex_indices.len() != count {
        warn!(
            "Model vertex indices do not match the mesh of field model {}",
            model.name
        );
        return None;
    }
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![
            [
                u16::try_from(joint_index.checked_add(5)?).ok()?,
                0,
                0,
                0
            ];
            count
        ]),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
        vec![[1.0, 0.0, 0.0, 0.0]; count],
    );
    let mut centers = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    for (positions, directions) in geometry
        .positions
        .chunks_exact(3)
        .zip(geometry.normals.chunks_exact(3))
    {
        let center = (positions[0] + positions[1] + positions[2]) / 3.0;
        let normal = (directions[0] + directions[1] + directions[2]) / 3.0;
        for _ in 0..3 {
            centers.push(center.to_array());
            normals.push(normal.to_array());
        }
    }
    mesh.insert_attribute(FIELD_MODEL_ATTRIBUTE_SHINE_CENTER, centers);
    mesh.insert_attribute(FIELD_MODEL_ATTRIBUTE_SHINE_NORMAL, normals);
    let mut eye_slot_index = None;
    let mesh_type = if geometry.uvs.is_some() {
        let second_eye_material_index =
            eye_material_start_index.and_then(|index| index.checked_add(1));
        if eye_material_start_index == Some(mesh_index) {
            eye_slot_index = Some(0);
        } else if second_eye_material_index == Some(mesh_index) {
            eye_slot_index = Some(1);
        }
        build_textured_mesh_type(model, p, mesh_index, current_texture_offset)?
    } else {
        FieldModelMeshType::Colored
    };
    Some(FieldModelMesh {
        joint_index,
        mesh,
        mesh_type,
        source_colors: geometry.colors,
        source_positions: geometry.positions,
        model_vertex_indices,
        eye_slot_index,
    })
}
