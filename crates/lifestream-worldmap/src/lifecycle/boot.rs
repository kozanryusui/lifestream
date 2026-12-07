//! Loads required world resources during the application boot phase.
//!
//! Terrain families and script catalogs enter [`WorldResources`]. Display asset
//! loaders run in their owning world plugins during the same required boot phase.

use super::{resources::FamilyResources, WorldResources};
use crate::{catalog::textures, terrain, textures as terrain_textures, WorldMapKind};
use lifestream_app::language::{log_reload_failure, LanguageReload};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;

use anyhow::Result as AnyResult;
use bevy::prelude::*;
use lifestream_formats::world::{
    WorldEvents, WorldFieldDestinations, WorldMessages, WorldTextureAnimations,
};
use lifestream_vfs::VFS;
use lifestream_vm_world::WorldProgram;
use log::info;
use std::sync::Arc;

/// Registers required world loading before optional startup scene requests.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(
        LanguageReload,
        load_required_world_assets
            .pipe(log_reload_failure)
            .in_set(AppLoadSystems::RequiredResources),
    );
    app.add_systems(
        OnEnter(AppState::LoadRequiredResources),
        load_required_world_assets.in_set(AppLoadSystems::RequiredResources),
    );
}

/// Loads the world resources during the required-resource boot phase.
fn load_required_world_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) -> Result {
    let vfs = &vfs.vfs;
    let timing: WorldTextureAnimations = vfs.get_parsed("ff7/data/wm/wm.ta")?;
    let surface = load_family(vfs, &timing, WorldMapKind::Surface, &mut images)?;
    let underwater = load_family(vfs, &timing, WorldMapKind::Underwater, &mut images)?;
    let glacier = load_family(vfs, &timing, WorldMapKind::Glacier, &mut images)?;
    let messages: WorldMessages = vfs.get_parsed("ff7/data/wm/mes")?;
    let destinations: WorldFieldDestinations = vfs.get_parsed("ff7/data/wm/field.tbl")?;
    commands.insert_resource(WorldResources {
        surface,
        underwater,
        glacier,
        messages: messages
            .messages
            .into_iter()
            .map(|message| message.text)
            .collect(),
        destinations,
    });
    info!("World resources loaded");
    Ok(())
}

/// Loads a map family's terrain, texture pages, and event program.
fn load_family(
    vfs: &VFS,
    timing: &WorldTextureAnimations,
    kind: WorldMapKind,
    images: &mut Assets<Image>,
) -> AnyResult<FamilyResources> {
    let (map_path, event_path) = match &kind {
        WorldMapKind::Surface => ("ff7/data/wm/wm0.map", "ff7/data/wm/wm0.ev"),
        WorldMapKind::Underwater => ("ff7/data/wm/wm2.map", "ff7/data/wm/wm2.ev"),
        WorldMapKind::Glacier => ("ff7/data/wm/wm3.map", "ff7/data/wm/wm3.ev"),
    };
    let events: WorldEvents = vfs.get_parsed(event_path)?;
    let catalog = textures::catalog(&kind, timing)?;
    Ok(FamilyResources {
        terrain: terrain::load(vfs, map_path, &catalog, kind)?,
        textures: terrain_textures::load(vfs, &catalog, images)?,
        program: Arc::new(WorldProgram::compile(events)?),
    })
}
