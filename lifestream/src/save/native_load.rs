//! Native Continue requests restore saved memory and report activation outcomes.
//!
//! The browser owns confirmation and fades. [`NativeLoadPending`] keeps the
//! memory before the load until the destination scene reports readiness or
//! failure. A destination that fails to start is a critical error: the memory
//! before the load comes back, [`MenuAbort`] removes the browser and the scene
//! director returns to the title screen.

use super::activation::stage_saved_field;
use lifestream_app::game::save::{
    localize_loaded_save, read_extension_for, LoadedDestination, NativeLoadOutcome,
    NativeLoadRequest,
};
use lifestream_app::game::GameMemory;
use lifestream_app::vfs::VFS;
use lifestream_field::data::FieldDataTransforms;
use lifestream_field::input::FieldInputStatus;
use lifestream_field::{
    map::{
        jump::{FieldMapJumpSpawn, ValidateSavedPlacement},
        FieldMapList,
    },
    Field, FieldPhase, FieldStart,
};
use lifestream_menu::host::MenuAbort;
use lifestream_worldmap::WorldArrival;

use super::resources::StartupNativeLoad;

use anyhow::{anyhow, bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{Parsable, PcSave};
use lifestream_localization::Localization;
use lifestream_state::{
    autosave::{SaveTargetLocation, SaveTargetSpawn},
    NativeResumeDestination,
};
use lifestream_state::{PcSaveSlotIndex, SaveExtensionFile};
use log::{error, info, warn};
use std::{fs::File, io::BufReader};

/// Distinguishes field staging from world acceptance feedback.
#[derive(PartialEq, Eq)]
enum NativeLoadRoute {
    /// Field initialization reports readiness through [`FieldPhase`].
    Field,
    /// World gameplay reports readiness through its running state.
    World,
}

/// Marks a native load that waits for its destination scene.
///
/// [`load_native`] inserts it after it stages the destination. The finisher of
/// the destination route removes it when the scene becomes ready or fails.
/// While it exists, [`load_native`] ignores new requests.
#[derive(Resource)]
pub(super) struct NativeLoadPending {
    /// Authoritative memory and demonstration state before loading began,
    /// restored when the destination fails to start.
    previous: GameMemory,
    /// Destination scene that reports readiness or failure.
    route: NativeLoadRoute,
}

/// Processes confirmed native requests during Update after browser input.
pub(super) fn load_native(
    mut commands: Commands,
    mut requests: MessageReader<NativeLoadRequest>,
    mut outcomes: MessageWriter<NativeLoadOutcome>,
    mut game: ResMut<GameMemory>,
    vfs: Res<VFS>,
    maps: Res<FieldMapList>,
    transforms: Res<FieldDataTransforms>,
    pending: Option<Res<NativeLoadPending>>,
    localization: Res<Localization>,
    mut start: FieldStart,
) {
    for request in requests.read() {
        if pending.is_some() {
            continue;
        }
        let previous = game.clone();
        match prepare_native(
            &mut commands,
            request,
            &mut game,
            &vfs,
            &maps,
            &transforms,
            &localization,
            &mut start,
        ) {
            Ok(route) => {
                commands.insert_resource(NativeLoadPending { previous, route });
            }
            Err(error) => {
                error!("Native save activation failed: {error:#}");
                outcomes.write(NativeLoadOutcome::Failed);
            }
        }
        break;
    }
}

/// Reports native world loading success when world gameplay begins.
pub(super) fn finish_world(
    mut commands: Commands,
    pending: Option<Res<NativeLoadPending>>,
    mut outcomes: MessageWriter<NativeLoadOutcome>,
) {
    if pending.is_some_and(|pending| pending.route == NativeLoadRoute::World) {
        commands.remove_resource::<NativeLoadPending>();
        outcomes.write(NativeLoadOutcome::Ready(LoadedDestination::World));
    }
}

/// Restores the memory before a native world load when
/// [`lifestream_worldmap::WorldPhase::Failed`] starts.
///
/// The world failure handler sends [`MenuAbort`], which removes the browser.
pub(super) fn fail_world(
    mut commands: Commands,
    pending: Option<Res<NativeLoadPending>>,
    mut game: ResMut<GameMemory>,
) {
    let Some(pending) = pending else {
        return;
    };
    if pending.route != NativeLoadRoute::World {
        return;
    }
    error!("The saved world map did not start");
    commands.remove_resource::<NativeLoadPending>();
    *game = pending.previous.clone();
}

/// Validates saved memory and resolves the destination before field setup starts.
fn prepare_native(
    commands: &mut Commands,
    request: &NativeLoadRequest,
    game: &mut GameMemory,
    vfs: &VFS,
    maps: &FieldMapList,
    transforms: &FieldDataTransforms,
    localization: &Localization,
    start: &mut FieldStart,
) -> Result<NativeLoadRoute> {
    let mut memory = game.initial_memory.clone();
    memory.load_pc_save_slot(&request.save, &request.slot)?;
    if localize_loaded_save(&mut memory, &game.initial_memory, localization) {
        info!("Reset the names of a save with another text encoding");
    }
    memory.load_save_extension(&request.extension, &request.save, &request.slot);
    memory.prepare_for_gameplay()?;
    let (map_id, spawn) = match memory.native_resume_destination() {
        NativeResumeDestination::Field {
            map_id,
            x,
            y,
            triangle,
            direction,
        } => (
            map_id,
            SaveTargetSpawn {
                x,
                y,
                walkmesh: triangle,
                direction,
            },
        ),
        NativeResumeDestination::World => {
            let snapshot = memory.world_snapshot()?;
            game.replace_memory(memory);
            commands.insert_resource(WorldArrival::Other {
                family: snapshot.family,
            });
            return Ok(NativeLoadRoute::World);
        }
        NativeResumeDestination::Unsupported { module } => {
            bail!("Save module {module} is not supported.")
        }
    };
    let name = maps
        .field_name_for_map_id(map_id)
        .map_err(|error| anyhow!("resolve saved map: {error}"))?;
    memory.set_last_field_id(map_id);
    let target = SaveTargetLocation {
        target_map_id: map_id,
        target_field_name: name,
        spawn: Some(spawn),
    };
    stage_saved_field(
        commands,
        vfs,
        &target,
        Some(memory),
        &game.memory,
        start,
        transforms,
    )?;
    commands.insert_resource(ValidateSavedPlacement);
    Ok(NativeLoadRoute::Field)
}

/// Commits successful setup or restores memory after a failed field scene.
///
/// A failed field leaves the scene stack, which despawns its entities. The
/// failure sends [`MenuAbort`], which removes the browser.
pub(super) fn finish_native(
    mut commands: Commands,
    pending: Option<Res<NativeLoadPending>>,
    state: Option<Res<State<FieldPhase>>>,
    mut game: ResMut<GameMemory>,
    mut outcomes: MessageWriter<NativeLoadOutcome>,
    mut menus: MessageWriter<MenuAbort>,
    mut input: ResMut<FieldInputStatus>,
) {
    let Some(pending) = pending else {
        return;
    };
    if pending.route != NativeLoadRoute::Field {
        return;
    }
    commands.remove_resource::<NativeLoadPending>();
    commands.remove_resource::<ValidateSavedPlacement>();
    if state.is_some_and(|state| *state.get() == FieldPhase::Ready) {
        input.capture_for_continue();
        outcomes.write(NativeLoadOutcome::Ready(LoadedDestination::Field));
    } else {
        error!("The saved field did not start");
        *game = pending.previous.clone();
        commands.remove_resource::<Field>();
        commands.remove_resource::<FieldMapJumpSpawn>();
        menus.write(MenuAbort);
    }
}

/// Sends the command-line native load request once the application runs.
///
/// The request takes the same route as a confirmed Continue; failures log and
/// leave the application without a scene.
pub(super) fn request_startup(
    mut commands: Commands,
    startup: Option<Res<StartupNativeLoad>>,
    mut requests: MessageWriter<NativeLoadRequest>,
) {
    let Some(startup) = startup else {
        return;
    };
    commands.remove_resource::<StartupNativeLoad>();
    let request = (|| -> Result<NativeLoadRequest> {
        let file = File::open(&startup.path)
            .with_context(|| format!("open {}", startup.path.display()))?;
        let save = PcSave::from_reader(&mut BufReader::new(file))
            .with_context(|| format!("decode {}", startup.path.display()))?;
        let slot = PcSaveSlotIndex::new(startup.slot)?;
        let extension = read_extension_for(&startup.path).unwrap_or_else(|error| {
            warn!("Save extension ignored: {error:#}");
            SaveExtensionFile::default()
        });
        Ok(NativeLoadRequest {
            save,
            slot,
            extension,
        })
    })();
    match request {
        Ok(request) => {
            info!(
                "Loading native save {} slot {}",
                startup.path.display(),
                startup.slot + 1
            );
            requests.write(request);
        }
        Err(error) => error!("Startup native save load failed: {error:#}"),
    }
}
