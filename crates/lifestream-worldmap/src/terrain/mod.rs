//! Owns unbent world geometry and deterministic surface selection.
//!
//! State entry installs terrain as a resource. Simulation changes its
//! stage geometry; queries and presentation read the same canonical cells.
//! [`WorldBaseTerrainBlocks`] removes the stage replacements of selected
//! blocks at each world entry.

mod access;
mod bridge;
mod geometry;
mod load;
mod mapping;
mod query;
mod stage;
mod triangle;

pub use access::is_bridge;
pub(crate) use access::{ground_offset, TerrainAccess};
pub(crate) use geometry::{TerrainFace, TerrainHit, TerrainMesh};
pub(crate) use lifestream_formats::world::terrain::attributes::TerrainType;
pub(crate) use load::load;
pub(crate) use stage::TerrainStage;

use crate::{
    lifecycle::{WorldInitSystems, WorldResources},
    vm::WorldRuntime,
    WorldMapKind, WorldPhase,
};

use bevy::prelude::*;
pub(crate) use bridge::BridgeActor;
use bridge::Bridges;
use std::sync::Arc;

/// Registers terrain creation for each world initialization.
pub(super) struct WorldTerrainPlugin;

impl Plugin for WorldTerrainPlugin {
    /// Installs terrain before the first script pass.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            initialize.in_set(WorldInitSystems::Create),
        )
        .init_resource::<WorldBaseTerrainBlocks>();
    }
}

/// Lists the surface blocks that keep their base geometry at every story
/// stage.
///
/// Plugins write it at any time; the world map reads it at each world entry.
/// The vanilla game leaves it empty.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldBaseTerrainBlocks {
    /// Canonical block column and row in the 9 by 7 grid of 4 by 4 meshes.
    pub blocks: Vec<(u8, u8)>,
}

/// Restores the selected terrain family and saved bridge state.
fn initialize(
    mut commands: Commands,
    resources: Res<WorldResources>,
    runtime: Res<WorldRuntime>,
    base_blocks: Res<WorldBaseTerrainBlocks>,
) {
    let family = match &runtime.state.configuration.selection.family {
        WorldMapKind::Surface => &resources.surface,
        WorldMapKind::Underwater => &resources.underwater,
        WorldMapKind::Glacier => &resources.glacier,
    };
    let mut terrain = family.terrain.clone();
    terrain.keep_base_blocks(&base_blocks.blocks);
    terrain.restore_bridges(
        runtime.state.saved.bridge_amplitudes,
        runtime.state.saved.bridge_phase,
        runtime.state.saved.bridge_recovery,
    );
    commands.insert_resource(terrain);
}

/// Owns canonical terrain meshes and the authoritative stage during world gameplay.
/// The terrain plugin replaces it on world initialization. Fixed simulation changes it.
#[derive(Resource, Clone)]
pub struct WorldTerrain {
    /// Active geometry for each 36 by 28 canonical cell, in world units.
    ///
    /// Cells share geometry with the loaded terrain family, so a world entry
    /// copies handles. Bridge animation copies a cell before it changes it.
    meshes: Vec<Arc<TerrainMesh>>,
    /// Surface cells whose geometry changes at a story stage boundary.
    stage_patches: Vec<stage::StagePatch>,
    /// Session terrain family, fixed after conversion.
    pub family: WorldMapKind,
    /// Simulation-owned effective replacement stage.
    ///
    /// Change this at a simulation boundary and re-query retained hits. Presentation
    /// reads the current cells before extraction.
    pub(super) stage: TerrainStage,
    /// Surface bridge state; absent for underwater and Glacier geometry.
    bridges: Option<Bridges>,
    /// Incremented when bridge positions change and display batches need refresh.
    pub revision: u64,
}
