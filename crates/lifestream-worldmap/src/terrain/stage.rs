//! Selects story stage geometry for surface terrain.
//!
//! Loading turns the replacement blocks of
//! [`STAGE_REPLACEMENTS`](lifestream_formats::world::terrain::stage::STAGE_REPLACEMENTS)
//! into canonical cell patches. Simulation
//! selects the active geometry before actors query their new ground positions.

use super::{TerrainMesh, WorldTerrain};

pub(crate) use lifestream_vm_world::host::presentation::environment::TerrainStage;
use std::sync::Arc;

/// Holds both geometries for a canonical cell affected by a story stage.
#[derive(Clone)]
pub(super) struct StagePatch {
    /// Row-major index of the canonical cell in world X/Z order.
    pub(super) coordinate_index: usize,
    /// Canonical block column and row of the cell in the 9 by 7 block grid.
    pub(super) block: (u8, u8),
    /// First stage that uses replacement geometry.
    pub(super) first_stage: TerrainStage,
    /// Geometry selected before the replacement stage.
    pub(super) base: Arc<TerrainMesh>,
    /// Geometry selected from the replacement stage onward.
    pub(super) replacement: Arc<TerrainMesh>,
}

impl WorldTerrain {
    /// Selects surface cell geometry for a story stage before actor placement.
    pub(crate) fn set_stage(&mut self, stage: TerrainStage) {
        if self.stage == stage {
            return;
        }
        for patch in &self.stage_patches {
            let was_replaced = self.stage >= patch.first_stage;
            let replace = stage >= patch.first_stage;
            if was_replaced != replace {
                self.meshes[patch.coordinate_index] = if replace {
                    patch.replacement.clone()
                } else {
                    patch.base.clone()
                };
            }
        }
        self.stage = stage;
    }

    /// Removes the stage replacements of the listed blocks, so that they keep
    /// their base geometry at every stage.
    ///
    /// Runs before the first script pass of a world entry.
    pub(super) fn keep_base_blocks(&mut self, blocks: &[(u8, u8)]) {
        let stage = self.stage;
        let meshes = &mut self.meshes;
        self.stage_patches.retain(|patch| {
            if !blocks.contains(&patch.block) {
                return true;
            }
            if stage >= patch.first_stage {
                meshes[patch.coordinate_index] = patch.base.clone();
            }
            false
        });
    }
}
