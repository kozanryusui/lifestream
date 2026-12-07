//! Retains terrain families and script catalogs for world scene construction.
//!
//! Required-resource boot registers map families and script data. Render
//! subsystems retain their own asset resources after boot.

use crate::{terrain::WorldTerrain, textures::TerrainTextureCatalog};

use bevy::prelude::Resource;
use lifestream_formats::{common::text::Character, world::WorldFieldDestinations};
use lifestream_vm_world::WorldProgram;
use std::sync::Arc;

/// Retains terrain, image handles, and script code for a map family.
pub(crate) struct FamilyResources {
    /// Terrain geometry and mutable bridge template for the family.
    pub(crate) terrain: WorldTerrain,
    /// Terrain image handles and animation sequences for the family.
    pub(crate) textures: TerrainTextureCatalog,
    /// Compiled script instructions for the family.
    pub(crate) program: Arc<WorldProgram>,
}

/// Retains map families and script catalogs until the application shuts down.
///
/// Required-resource boot produces this resource. Scene construction clones
/// selected texture handles and mutable terrain state.
#[derive(Resource)]
pub(crate) struct WorldResources {
    /// Surface terrain and terrain textures.
    pub(crate) surface: FamilyResources,
    /// Underwater terrain and terrain textures.
    pub(crate) underwater: FamilyResources,
    /// Glacier terrain and terrain textures.
    pub(crate) glacier: FamilyResources,
    /// Decoded world messages indexed by script message number.
    pub(crate) messages: Vec<Vec<Character>>,
    /// Outgoing world-to-field placements.
    pub(crate) destinations: WorldFieldDestinations,
}
