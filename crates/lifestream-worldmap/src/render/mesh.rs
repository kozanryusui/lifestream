//! Expands source faces into texture batches for a visible terrain placement.
//!
//! Mesh UVs use signed texels. Materials supply frame-specific normalization;
//! source-vertex indices locate bridge geometry when a revision changes.

use crate::{terrain::TerrainMesh, textures::TextureSlot};

use anyhow::{Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages, camera::primitives::Aabb, mesh::PrimitiveTopology, prelude::*,
};
use std::collections::BTreeMap;

/// Retains a display mesh's correspondence to immutable source vertices.
pub(super) struct DisplayBatch {
    /// Scene entity whose culling bounds follow the display view.
    pub entity: Entity,
    /// Native geometry mesh owned by the placement and its scene child.
    pub mesh: Handle<Mesh>,
    /// Bounds of the unbent mesh in placement-local world units.
    pub bounds: Aabb,
    /// Source-vertex index for each expanded display vertex.
    pub vertices: Vec<u8>,
}

/// Builds texture batches with checked indices and optional texel inset.
pub(super) fn batches(
    source: &TerrainMesh,
    slots: &[TextureSlot],
    inset: bool,
) -> Result<Vec<(usize, Mesh, Vec<u8>)>> {
    let mut groups: BTreeMap<usize, (Vec<u8>, Vec<[f32; 2]>)> = BTreeMap::new();
    for face in &source.faces {
        let slot = slots
            .get(face.texture)
            .context("terrain texture slot is missing")?;
        let centroid = ((face.uv[0] + face.uv[1] + face.uv[2]) / 3.0).floor();
        let (indices, uvs) = groups.entry(face.texture).or_default();
        // Source faces are clockwise; reverse winding for Bevy's upward front faces.
        for corner in (0..3).rev() {
            let mut uv = face.uv[corner];
            if inset {
                for axis in 0..2 {
                    uv[axis] += if uv[axis] > centroid[axis] { -1.0 } else { 1.0 };
                }
            }
            indices.push(face.vertices[corner]);
            uvs.push((uv - slot.origin).to_array());
        }
    }
    groups
        .into_iter()
        .map(|(texture, (indices, uv))| {
            let mut positions = Vec::with_capacity(indices.len());
            let mut normals = Vec::with_capacity(indices.len());
            for index in &indices {
                let position = source
                    .positions
                    .get(usize::from(*index))
                    .context("terrain source position is missing")?;
                let normal = source
                    .normals
                    .get(usize::from(*index))
                    .context("terrain shading normal is missing")?;
                positions.push(position.to_array());
                normals.push(normal.to_array());
            }
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            Ok((texture, mesh, indices))
        })
        .collect()
}
