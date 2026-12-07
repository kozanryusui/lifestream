//! Expands MAP source blocks into canonical terrain cells.
//!
//! Loading resolves family repetition and retains surface stage variants.
//! Queries and presentation read the active 36 by 28 cell grid.

use super::{
    bridge::Bridges,
    stage::{StagePatch, TerrainStage},
    TerrainMesh, WorldTerrain,
};
use crate::{coordinates, WorldMapKind};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use lifestream_formats::world::terrain::stage::STAGE_REPLACEMENTS;
use std::sync::Arc;

/// Number of meshes along one edge of a MAP source block.
const SOURCE_BLOCK_EDGE: i32 = 4;
/// Number of meshes in a MAP source block.
const SOURCE_BLOCK_MESHES: usize = 16;
/// Number of source blocks along the canonical world X axis.
const BLOCK_COLUMNS: i32 = coordinates::MESH_COLUMNS / SOURCE_BLOCK_EDGE;
/// Number of source blocks along the canonical world Z axis.
const BLOCK_ROWS: i32 = coordinates::MESH_ROWS / SOURCE_BLOCK_EDGE;
/// Underwater source-block columns and rows.
const UNDERWATER_BLOCK_GRID: IVec2 = IVec2::new(3, 4);
/// Canonical block where the underwater source grid begins.
const UNDERWATER_ORIGIN: IVec2 = IVec2::new(3, 2);
/// Glacier source-block columns and rows.
const GLACIER_BLOCK_GRID: IVec2 = IVec2::new(2, 2);
/// First canonical block remapped across each Glacier seam.
const GLACIER_SEAM: IVec2 = IVec2::new(4, 3);

impl WorldTerrain {
    /// Expands source blocks into canonical cells and surface stage patches.
    pub(crate) fn new(blocks: Vec<Vec<TerrainMesh>>, family: WorldMapKind) -> Result<Self> {
        let required = match family {
            WorldMapKind::Surface => {
                (BLOCK_COLUMNS * BLOCK_ROWS) as usize + STAGE_REPLACEMENTS.len()
            }
            WorldMapKind::Underwater => {
                (UNDERWATER_BLOCK_GRID.x * UNDERWATER_BLOCK_GRID.y) as usize
            }
            WorldMapKind::Glacier => (GLACIER_BLOCK_GRID.x * GLACIER_BLOCK_GRID.y) as usize,
        };
        ensure!(
            blocks.len() >= required,
            "terrain family {family:?} needs {required} blocks"
        );
        ensure!(
            blocks
                .iter()
                .all(|block| block.len() == SOURCE_BLOCK_MESHES),
            "terrain blocks need {SOURCE_BLOCK_MESHES} meshes"
        );

        let blocks: Vec<Vec<Arc<TerrainMesh>>> = blocks
            .into_iter()
            .map(|block| block.into_iter().map(Arc::new).collect())
            .collect();
        let mut meshes =
            Vec::with_capacity((coordinates::MESH_COLUMNS * coordinates::MESH_ROWS) as usize);
        for mesh_z in 0..coordinates::MESH_ROWS {
            for mesh_x in 0..coordinates::MESH_COLUMNS {
                let block = IVec2::new(mesh_x / SOURCE_BLOCK_EDGE, mesh_z / SOURCE_BLOCK_EDGE);
                let slot = ((mesh_z % SOURCE_BLOCK_EDGE) * SOURCE_BLOCK_EDGE
                    + mesh_x % SOURCE_BLOCK_EDGE) as usize;
                let source_block = match family {
                    WorldMapKind::Surface => (block.y * BLOCK_COLUMNS + block.x) as usize,
                    WorldMapKind::Underwater => {
                        ((block.y - UNDERWATER_ORIGIN.y).rem_euclid(UNDERWATER_BLOCK_GRID.y)
                            * UNDERWATER_BLOCK_GRID.x
                            + (block.x - UNDERWATER_ORIGIN.x).rem_euclid(UNDERWATER_BLOCK_GRID.x))
                            as usize
                    }
                    WorldMapKind::Glacier => {
                        // Crossing the canonical seam changes parity on both axes.
                        let x = if block.x >= GLACIER_SEAM.x {
                            block.x - BLOCK_COLUMNS
                        } else {
                            block.x
                        };
                        let z = if block.y >= GLACIER_SEAM.y {
                            block.y - BLOCK_ROWS
                        } else {
                            block.y
                        };
                        (z.rem_euclid(GLACIER_BLOCK_GRID.y) * GLACIER_BLOCK_GRID.x
                            + x.rem_euclid(GLACIER_BLOCK_GRID.x)) as usize
                    }
                };
                meshes.push(blocks[source_block][slot].clone());
            }
        }

        let mut stage_patches = Vec::with_capacity(STAGE_REPLACEMENTS.len() * SOURCE_BLOCK_MESHES);
        if family == WorldMapKind::Surface {
            for definition in STAGE_REPLACEMENTS {
                for z in 0..SOURCE_BLOCK_EDGE {
                    for x in 0..SOURCE_BLOCK_EDGE {
                        let block = IVec2::new(
                            i32::from(definition.block_x),
                            i32::from(definition.block_z),
                        );
                        let coordinate = block * SOURCE_BLOCK_EDGE + IVec2::new(x, z);
                        let coordinate_index =
                            (coordinate.y * coordinates::MESH_COLUMNS + coordinate.x) as usize;
                        let slot = (z * SOURCE_BLOCK_EDGE + x) as usize;
                        stage_patches.push(StagePatch {
                            coordinate_index,
                            block: (definition.block_x, definition.block_z),
                            first_stage: definition.first_stage,
                            base: meshes[coordinate_index].clone(),
                            replacement: blocks[definition.source_block][slot].clone(),
                        });
                    }
                }
            }
        }

        let mut terrain = Self {
            meshes,
            stage_patches,
            family,
            stage: TerrainStage::Base,
            bridges: None,
            revision: 0,
        };
        if terrain.family == WorldMapKind::Surface {
            terrain.bridges = Some(Bridges::prepare(&terrain)?);
        }
        Ok(terrain)
    }

    /// Resolves wrapped world mesh coordinates to active canonical geometry.
    /// Construction guarantees a cell for every coordinate.
    pub(crate) fn mesh(&self, coordinate: IVec2) -> (usize, &TerrainMesh) {
        let x = coordinate.x.rem_euclid(coordinates::MESH_COLUMNS);
        let z = coordinate.y.rem_euclid(coordinates::MESH_ROWS);
        let index = (z * coordinates::MESH_COLUMNS + x) as usize;
        (index, &self.meshes[index])
    }
}
