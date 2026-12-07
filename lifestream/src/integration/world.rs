//! Coordinates field/world scene handoffs and transition autosaves.
//!
//! World owns exit fade and script drain. This adapter prepares the field before
//! freezing the source and accepts it after world memory capture succeeds; the
//! field becomes the active scene at the commit. A field that hands over to the
//! world map exits by itself. World loading stops every sound-effect channel,
//! as the original's world start does (`0075e683`), so a looping field sound
//! such as the snoring of field `zz1` ends at the handoff.

use crate::save::FieldAutosavePending;
use bevy::prelude::*;
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::scene::{Scene, SceneRequest, SceneStack};
use lifestream_app::vfs::VFS;
use lifestream_field::{
    data::FieldDataTransforms, encounter::FieldEncounterSettings, map::FieldMapList,
    vm::FieldScriptAnswers, world_exit,
};
use lifestream_media::audio::StopSound;
use lifestream_menu::host::MenuAbort;
use lifestream_types::SoundChannel;
use lifestream_worldmap::{
    capture_world_handoff, FieldExitPhase, NavigationMode, PendingTransition, WorldArrival,
    WorldAudio, WorldEncounterGate, WorldFade, WorldFieldExit, WorldFixedUpdate, WorldPhase,
    WorldRuntime, WorldSimulation, WorldTerrain, WorldTransitionSystems,
};
use log::error;

/// Retains the prepared field destination until world exit completes.
#[derive(Resource)]
struct WorldFieldDestination {
    /// Prepared destination consumed after the world fade and script drain finish.
    entry: Option<world_exit::WorldFieldEntry>,
}

/// Registers application work around world request acceptance and exit progression.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(
        WorldFixedUpdate,
        commit.in_set(WorldTransitionSystems::CommitField),
    )
    .add_systems(
        WorldFixedUpdate,
        begin_field.in_set(WorldTransitionSystems::BeginField),
    )
    .add_systems(Last, clear_retired_destination)
    .add_systems(First, gate_world_encounters)
    .add_systems(OnEnter(WorldPhase::Load), stop_sound_effects)
    .add_systems(OnEnter(WorldPhase::Failed), release_failed_world);
}

/// Stops every sound-effect channel when the world map loads.
fn stop_sound_effects(mut stops: MessageWriter<StopSound>) {
    for channel in SoundChannel::sound_effect_channels() {
        stops.write(StopSound { channel });
    }
}

/// Copies the field's random-battle switch to the world encounter gate in First.
fn gate_world_encounters(
    settings: Res<FieldEncounterSettings>,
    mut gate: ResMut<WorldEncounterGate>,
) {
    if gate.field_disabled != settings.random_disabled {
        gate.field_disabled = settings.random_disabled;
    }
}

/// Drops prepared field assets in Last after world exit work completes or aborts.
fn clear_retired_destination(
    mut commands: Commands,
    pending: Option<Res<WorldFieldExit>>,
    destination: Option<Res<WorldFieldDestination>>,
) {
    if pending.is_none() && destination.is_some() {
        commands.remove_resource::<WorldFieldDestination>();
    }
}

/// Captures world state after script drain and initializes the destination field.
fn commit(
    pending: Option<Res<WorldFieldExit>>,
    destination: Option<ResMut<WorldFieldDestination>>,
    runtime: Res<WorldRuntime>,
    simulation: Res<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    navigation: Res<NavigationMode>,
    mut memory: ResMut<GameMemory>,
    mut random: ResMut<GameRandom>,
    answers: Res<FieldScriptAnswers>,
    mut scenes: MessageWriter<SceneRequest>,
    mut commands: Commands,
    mut world_next: ResMut<NextState<WorldPhase>>,
) {
    let Some(pending) = pending else { return };
    if !matches!(pending.phase, FieldExitPhase::Finished) {
        return;
    }
    let Some(mut destination) = destination else {
        error!("world field exit has no prepared destination");
        world_next.set(WorldPhase::Failed);
        return;
    };
    if let Err(error) =
        capture_world_handoff(&runtime, &simulation, &terrain, &navigation, &mut memory)
    {
        error!("world field memory capture failed: {error:#}");
        world_next.set(WorldPhase::Failed);
        return;
    }
    let Some(entry) = destination.entry.take() else {
        error!("world field destination has already been consumed");
        world_next.set(WorldPhase::Failed);
        return;
    };
    if let Err(error) = world_exit::accept(
        entry,
        &mut memory.memory,
        &mut commands,
        &mut random,
        answers.0.clone(),
    ) {
        error!("world field startup failed: {error:#}");
        world_next.set(WorldPhase::Failed);
        return;
    }
    commands.insert_resource(FieldAutosavePending);
    // The field owns gameplay from here; the field scene starts in its load
    // phase with the staged destination.
    // The world leaves the scene stack with this request.
    scenes.write(SceneRequest::Goto(Scene::Field));
    commands.remove_resource::<WorldFieldExit>();
    commands.remove_resource::<WorldFieldDestination>();
}

/// Prepares a field destination and freezes gameplay before the exit fade.
fn begin_field(
    stack: Res<State<SceneStack>>,
    state: Option<Res<State<WorldPhase>>>,
    arrival: Option<Res<WorldArrival>>,
    pending: Option<Res<WorldFieldExit>>,
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    mut fade: ResMut<WorldFade>,
    mut audio: ResMut<WorldAudio>,
    mut stops: MessageWriter<StopSound>,
    vfs: Res<VFS>,
    map_list: Res<FieldMapList>,
    transforms: Res<FieldDataTransforms>,
    memory: Res<GameMemory>,
    mut commands: Commands,
    mut world_next: ResMut<NextState<WorldPhase>>,
) {
    if stack.active != Scene::World
        || !state
            .as_ref()
            .is_some_and(|state| *state.get() == WorldPhase::Ready)
        || arrival.is_some()
        || pending.is_some()
    {
        return;
    }
    let Some(PendingTransition::Field(placement)) = &runtime.state.pending_transition else {
        return;
    };
    match world_exit::prepare(&vfs, &map_list, placement, &memory.memory, &transforms) {
        Ok(entry) => {
            fade.request(16, true);
            if let Some(stop) = audio.release_vehicle() {
                stops.write(stop);
            }
            simulation.active = false;
            commands.insert_resource(WorldFieldDestination { entry: Some(entry) });
            commands.insert_resource(WorldFieldExit {
                phase: FieldExitPhase::Fading,
            });
            world_next.set(WorldPhase::Exit);
        }
        Err(error) => {
            error!("World field preparation failed: {error:#}");
            runtime.state.pending_transition = None;
        }
    }
}

/// Releases a failed world in its entry schedule before the title accepts input.
fn release_failed_world(
    mut commands: Commands,
    mut menus: MessageWriter<MenuAbort>,
    audio: Option<ResMut<WorldAudio>>,
    mut stops: MessageWriter<StopSound>,
) {
    if let Some(mut audio) = audio {
        if let Some(stop) = audio.release_vehicle() {
            stops.write(stop);
        }
    }
    commands.remove_resource::<WorldArrival>();
    commands.remove_resource::<WorldFieldExit>();
    commands.remove_resource::<WorldFieldDestination>();
    menus.write(MenuAbort);
}
