//! Refreshes display vertex positions after terrain geometry changes.
//!
//! The terrain resource owns cell positions. Placement meshes retain their
//! vertex correspondence and receive updates during presentation.

use super::TerrainScene;
use crate::terrain::WorldTerrain;

use anyhow::{Context as ContextExt, Result};
use bevy::{camera::primitives::MeshAabb, prelude::*};

/// Uploads current cell positions to the displayed placement meshes of swaying bridges.
///
/// Other placements keep their meshes, because bridge sway is the only
/// geometry change after loading.
pub(super) fn positions(
    scene: &mut TerrainScene,
    terrain: &WorldTerrain,
    meshes: &mut Assets<Mesh>,
) -> Result<()> {
    for placement in &mut scene.placements {
        let (mesh_id, source) = terrain.mesh(placement.coordinate);
        if !terrain.sways(mesh_id) {
            continue;
        }
        for batch in &mut placement.batches {
            let vertices = batch
                .vertices
                .iter()
                .map(|index| {
                    source
                        .positions
                        .get(usize::from(*index))
                        .map(|position| position.to_array())
                })
                .collect::<Option<Vec<_>>>()
                .context("display terrain vertex is missing")?;
            let mut mesh = meshes
                .get_mut(&batch.mesh)
                .context("display terrain mesh asset is missing")?;
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
            batch.bounds = mesh
                .get_aabb()
                .context("display terrain mesh has no positions")?;
        }
    }
    Ok(())
}
