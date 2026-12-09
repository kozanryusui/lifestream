//! Native save requests capture paused field or world gameplay and publish a selected slot.
//!
//! Memory owns preview and payload encoding. This service returns the published
//! container to the browser only after the container and its side file are
//! replaced.

use super::NativeSaveDirectory;
use lifestream_app::game::save::{
    publish, publish_extension, NativeWriteOutcome, NativeWriteRequest,
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_field::{save::FieldSaveCapture, FieldPhase};
use lifestream_state::character_state as character;
use lifestream_worldmap::{
    capture_world, NavigationMode, WorldMenuPhase, WorldRuntime, WorldSimulation, WorldTerrain,
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{Parsable, PcSave};
use log::warn;
use std::io::Cursor;

/// Captures and writes confirmed requests during Update while gameplay is paused.
pub(super) fn write_native(
    mut requests: MessageReader<NativeWriteRequest>,
    mut outcomes: MessageWriter<NativeWriteOutcome>,
    directory: Res<NativeSaveDirectory>,
    game: Res<GameMemory>,
    catalog: Res<ItemCatalog>,
    capture: FieldSaveCapture,
    stack: Res<State<SceneStack>>,
    field_state: Option<Res<State<FieldPhase>>>,
    world_simulation: Option<Res<WorldSimulation>>,
    world_runtime: Option<Res<WorldRuntime>>,
    world_terrain: Option<Res<WorldTerrain>>,
    world_navigation: Option<Res<NavigationMode>>,
) {
    for request in requests.read() {
        let result = prepare_and_publish(
            request,
            &directory,
            &game,
            &catalog,
            &capture,
            stack.gameplay(),
            field_state
                .as_ref()
                .is_some_and(|field_state| *field_state.get() == FieldPhase::Ready)
                && stack.active == Scene::Menu,
            world_simulation.as_deref(),
            world_runtime.as_deref(),
            world_terrain.as_deref(),
            world_navigation.as_deref(),
        );
        outcomes.write(match result {
            Ok(save) => NativeWriteOutcome::Saved(Box::new(save)),
            Err(error) => {
                warn!("Native save failed: {error:#}");
                NativeWriteOutcome::Failed
            }
        });
    }
}

/// Prepares an isolated memory candidate and publishes its encoded container.
fn prepare_and_publish(
    request: &NativeWriteRequest,
    directory: &NativeSaveDirectory,
    game: &GameMemory,
    catalog: &ItemCatalog,
    capture: &FieldSaveCapture,
    gameplay: &Scene,
    field_suspended: bool,
    world_simulation: Option<&WorldSimulation>,
    world_runtime: Option<&WorldRuntime>,
    world_terrain: Option<&WorldTerrain>,
    world_navigation: Option<&NavigationMode>,
) -> Result<PcSave> {
    let mut candidate = game.memory.clone();
    candidate.reconcile_field_party_from_menu();
    match gameplay {
        Scene::Field => {
            anyhow::ensure!(field_suspended, "field is not suspended for Save");
            let (map, spawn) = capture.capture()?;
            candidate.capture_native_field(map, &spawn);
        }
        Scene::World => {
            let simulation = world_simulation.context("missing world simulation")?;
            let runtime = world_runtime.context("missing world runtime")?;
            let terrain = world_terrain.context("missing world terrain")?;
            let navigation = world_navigation.context("missing world navigation")?;
            anyhow::ensure!(
                simulation.active && simulation.menu != WorldMenuPhase::Closed,
                "world is not paused for Save"
            );
            let snapshot =
                capture_world(runtime, simulation, Some(terrain), navigation, &candidate)?;
            candidate.capture_native_world(&snapshot)?;
        }
        other => bail!("{other:?} owns gameplay; saving is unavailable"),
    }
    for character in candidate.party_members() {
        if let Some(record) = candidate.character_record(&character) {
            let vitals = character::character_derived_vitals(catalog, record);
            let _ = candidate.apply_character_derived_vitals_for_character(&character, &vitals);
        }
    }
    let mut source = request.source.clone().unwrap_or_default();
    source.selection = request.selection;
    let mut bytes = Vec::new();
    candidate.write_pc_save(&mut bytes, &source, &request.slot)?;
    let saved = PcSave::from_reader(&mut Cursor::new(&bytes)).context("validate encoded save")?;
    // An unreadable side file fails the save before the container changes, so
    // the entries of other slots are not lost.
    let mut extension = directory.read_extension(&request.file)?;
    candidate.store_save_extension(&mut extension, &saved, &request.slot);
    publish(directory, &request.file, request.source.as_ref(), &bytes)?;
    publish_extension(directory, &request.file, &extension)?;
    Ok(saved)
}
