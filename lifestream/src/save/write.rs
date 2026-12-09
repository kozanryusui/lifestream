//! Captures destination scenes when accepted transitions reach gameplay.
//!
//! Field map jumps and world exits mark a pending field save. A ready field
//! supplies its current placement and memory. A world entered from a field or
//! world destination supplies its current placement and resource selection.

use super::file::write_autosave_file;
use super::load::StartupLoadPending;
use super::resources::AutosaveFolder;
use lifestream_app::game::GameMemory;
use lifestream_field::{map::jump::FieldDeparture, map::FieldMapList, save::FieldSaveCapture};
use lifestream_worldmap::{
    capture_world, NavigationMode, WorldArrival, WorldRuntime, WorldSimulation, WorldTerrain,
};

use bevy::prelude::*;
use lifestream_state::autosave::{AutosaveFile, AutosaveTarget, SaveTargetLocation};
use log::{info, warn};

/// Marks a destination field for an autosave when it becomes ready.
/// Accepted map jumps and world exits produce it; field entry or failure consumes it.
#[derive(Resource)]
pub(crate) struct FieldAutosavePending;

/// Marks an accepted field map jump for capture at destination entry.
pub(super) fn mark_field_autosave(mut commands: Commands, departure: Option<Res<FieldDeparture>>) {
    if departure.is_some_and(|departure| {
        departure.is_added() && matches!(*departure, FieldDeparture::Map { .. })
    }) {
        commands.insert_resource(FieldAutosavePending);
    }
}

/// Writes the loaded field's memory and controlled placement on ready entry.
/// The pending marker is consumed even when no autosave folder is configured.
pub(super) fn write_field_autosave(
    mut commands: Commands,
    folder: Option<Res<AutosaveFolder>>,
    pending: Option<Res<FieldAutosavePending>>,
    memory: Res<GameMemory>,
    maps: Res<FieldMapList>,
    capture: FieldSaveCapture,
) {
    if pending.is_none() {
        return;
    }
    commands.remove_resource::<FieldAutosavePending>();
    let Some(folder) = folder else { return };
    let (map_id, spawn) = match capture.capture() {
        Ok(placement) => placement,
        Err(error) => {
            warn!("Could not capture the loaded field for autosave: {error:#}");
            return;
        }
    };
    let name = match maps.field_name_for_map_id(map_id) {
        Ok(name) => name,
        Err(error) => {
            warn!("Could not resolve the loaded field for autosave: {error}");
            return;
        }
    };
    let save = AutosaveFile {
        memory: memory.memory.snapshot(),
        target: AutosaveTarget::Field(SaveTargetLocation {
            target_map_id: map_id,
            target_field_name: name.clone(),
            spawn: Some(spawn),
        }),
    };
    match write_autosave_file(&folder.folder, &name, &save) {
        Ok(path) => info!("Wrote autosave {}", path.display()),
        Err(error) => warn!("Failed to write field autosave for {name}: {error:#}"),
    }
}

/// Discards a pending field save when destination initialization fails.
pub(super) fn clear_field_autosave(mut commands: Commands) {
    commands.remove_resource::<FieldAutosavePending>();
}

/// Writes the entered world's memory, placement, and resource selection on running entry.
///
/// A field arrival saves the arrival, so loading replays it; other arrivals save a resume.
/// Startup loads retain their existing save and do not publish another.
pub(super) fn write_world_autosave(
    folder: Option<Res<AutosaveFolder>>,
    startup: Option<Res<StartupLoadPending>>,
    memory: Res<GameMemory>,
    runtime: Res<WorldRuntime>,
    simulation: Res<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    navigation: Res<NavigationMode>,
) {
    // Startup loads already have a save; only live transitions create a new entry save.
    if startup.is_some()
        || !matches!(
            &runtime.state.configuration.arrival,
            WorldArrival::Field { .. } | WorldArrival::FamilyTransition { .. }
        )
    {
        return;
    }
    let Some(folder) = folder else { return };
    let snapshot = match capture_world(
        &runtime,
        &simulation,
        Some(&terrain),
        &navigation,
        &memory.memory,
    ) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            warn!("Could not capture the loaded world for autosave: {error:#}");
            return;
        }
    };
    let mut saved_memory = memory.memory.clone();
    if let Err(error) = saved_memory.write_world_snapshot(&snapshot) {
        warn!("Could not store world placement in autosave: {error:#}");
        return;
    }
    let save = AutosaveFile {
        memory: saved_memory.snapshot(),
        // A field arrival replays on load, as the original ignores the saved
        // controlled model for field arrivals; a scripted Warship voyage has a
        // controlled model that a resume cannot restore.
        target: match &runtime.state.configuration.arrival {
            WorldArrival::Field { destination } => AutosaveTarget::WorldFieldArrival {
                destination: *destination,
            },
            _ => AutosaveTarget::WorldResume {
                selection: runtime.state.configuration.selection.clone(),
            },
        },
    };
    match write_autosave_file(&folder.folder, "world", &save) {
        Ok(path) => info!("Wrote autosave {}", path.display()),
        Err(error) => warn!("Failed to write world autosave: {error:#}"),
    }
}
