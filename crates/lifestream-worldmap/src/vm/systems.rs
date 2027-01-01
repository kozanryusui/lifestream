//! Runs world scripts after player terrain acceptance and camera control.
//!
//! Ordinary passes borrow persistent memory once per fixed tick. The transition
//! owner runs exit continuations while other world clocks remain stopped.

use super::WorldRuntime;
use crate::{
    audio::{self, AudioCommand},
    chocobo::ChocoboSequence,
    encounter::WorldEncounterState,
    entrance,
    environment::Environment,
    navigation::NavigationMode,
    session::WorldSimulation,
    terrain::WorldTerrain,
    WorldChocoboCatch, WorldCraterBarrier, WorldDestinationOverrides, WorldDialog,
    WorldEntranceLocks, WorldEntranceRiders, WorldModel, WorldModelSpawns, WorldPhase,
    WorldZoneEntrances,
};
use lifestream_app::game::entrance::{WorldEntranceChecked, WorldEntranceShuffle};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_state::BankId;
use lifestream_vm_world::CaughtChocobo;

use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use log::error;
use rand::RngExt;

/// Reports whether accepted gameplay permits dialog and other late logical clocks.
pub fn simulation_running(
    state: Option<Res<State<WorldPhase>>>,
    simulation: Option<Res<WorldSimulation>>,
) -> bool {
    matches!(simulation, Some(simulation) if state.as_ref().is_some_and(|state| *state.get() == WorldPhase::Ready) && simulation.running())
}

/// Chocobo state byte of bank 1: bit 0 a wild chocobo is owned, bit 1 the
/// party rides, bits 2..6 the color of a stable chocobo out on the map.
const CHOCOBO_STATE: u8 = 126;

/// Bit of [`CHOCOBO_STATE`] that marks an owned wild chocobo.
const WILD_OWNED: u8 = 0b1;

/// Bits of [`CHOCOBO_STATE`] that hold a stable chocobo color.
const STABLE_COLORS: u8 = 0b0111_1100;

/// Byte of bank 1 that the chocobo battle AI sets to 1 for a catch; the
/// world init mounts the caught chocobo while it is set.
const CAUGHT_CHOCOBO: u8 = 84;

/// Runs system event 0 after resource owners install fresh scene state.
///
/// With [`CaughtChocobo::Kept`] and a stable chocobo color set, it first
/// removes the wild chocobo and a pending catch.
///
/// After the first script pass, [`entrance::remount_rider`] puts a party
/// that arrives at a remounting [`WorldEntranceRiders`] entrance back on its
/// ridden chocobo. Failure enters [`WorldPhase::Failed`].
pub(crate) fn initialize(
    mut memory: ResMut<GameMemory>,
    mut runtime: ResMut<WorldRuntime>,
    simulation: Option<ResMut<WorldSimulation>>,
    terrain: Option<ResMut<WorldTerrain>>,
    dialog: Option<ResMut<WorldDialog>>,
    mut dialogs: ResMut<DialogHost>,
    environment: Option<ResMut<Environment>>,
    navigation: Option<ResMut<NavigationMode>>,
    chocobo: Option<ResMut<ChocoboSequence>>,
    mut random: ResMut<GameRandom>,
    mut next: ResMut<NextState<WorldPhase>>,
    locks: Res<WorldEntranceLocks>,
    overrides: Res<WorldDestinationOverrides>,
    riders: Res<WorldEntranceRiders>,
    zones: Res<WorldZoneEntrances>,
    (catch, spawns, shuffle, barrier): (
        Res<WorldChocoboCatch>,
        Res<WorldModelSpawns>,
        Res<WorldEntranceShuffle>,
        Res<WorldCraterBarrier>,
    ),
) {
    runtime.state.entrance_locks = locks.clone();
    runtime.state.model_spawns = spawns.clone();
    runtime.state.zone_entrances = zones.clone();
    runtime.state.crater_barrier = barrier.clone();
    runtime.state.destination_overrides = overrides.clone();
    runtime.state.entrance_shuffle = shuffle.clone();
    runtime.state.entrance_riders = riders.clone();
    runtime.vm.caught_chocobo = catch.caught;
    let (
        Some(mut simulation),
        Some(mut terrain),
        Some(mut dialog),
        Some(mut environment),
        Some(mut navigation),
        Some(mut chocobo),
    ) = (
        simulation,
        terrain,
        dialog,
        environment,
        navigation,
        chocobo,
    )
    else {
        error!("world initialization is missing scene state");
        next.set(WorldPhase::Failed);
        return;
    };
    memory
        .memory
        .apply_world_menu_entry_policy(&runtime.state.configuration.selection.family);
    // A stable chocobo out on the map (a color in `bank1[126]` bits 2..6) wins
    // over a wild one. The init script spawns the wild chocobo from bit 0 and
    // mounts a fresh catch from `bank1[84]`, so both clear before it runs.
    let chocobos = memory.memory.read_u8(&BankId::Bank1U8, CHOCOBO_STATE);
    if catch.caught == CaughtChocobo::Kept && chocobos & STABLE_COLORS != 0 {
        memory
            .memory
            .write_u8(&BankId::Bank1U8, CHOCOBO_STATE, chocobos & !WILD_OWNED);
        memory.memory.write_u8(&BankId::Bank1U8, CAUGHT_CHOCOBO, 0);
    }
    if let Err(error) = runtime.initialize(
        &mut memory.memory,
        &mut simulation,
        &mut terrain,
        &mut dialog,
        &mut dialogs,
        &mut environment,
        &mut navigation,
        &mut chocobo,
        &mut random.rng,
    ) {
        error!("world script initialization failed: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    if let Err(error) = entrance::remount_rider(&mut runtime, &memory.memory, &mut simulation) {
        error!("arriving world rider could not remount: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    next.set(WorldPhase::InitVm);
}

/// Executes scripts after input and environment sampling.
///
/// It copies changed [`WorldEntranceLocks`], [`WorldDestinationOverrides`],
/// [`WorldEntranceShuffle`], [`WorldEntranceRiders`], [`WorldZoneEntrances`]
/// and [`WorldCraterBarrier`] in every frame, also while the simulation does not run. Before the pass it
/// gives control back when a closed refusal window ends. After the pass it
/// requests the destination of a rider entrance that the ridden chocobo
/// enters or of a zone entrance that the controlled model comes close to,
/// raises or drops the crater barrier, and reports the entrances that the party tried to enter as
/// [`WorldEntranceChecked`].
pub(crate) fn tick(
    mut memory: ResMut<GameMemory>,
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    mut terrain: ResMut<WorldTerrain>,
    mut dialog: ResMut<WorldDialog>,
    mut dialogs: ResMut<DialogHost>,
    mut environment: ResMut<Environment>,
    mut navigation: ResMut<NavigationMode>,
    mut chocobo: ResMut<ChocoboSequence>,
    mut random: ResMut<GameRandom>,
    mut next: ResMut<NextState<WorldPhase>>,
    locks: Res<WorldEntranceLocks>,
    overrides: Res<WorldDestinationOverrides>,
    riders: Res<WorldEntranceRiders>,
    zones: Res<WorldZoneEntrances>,
    (catch, shuffle, barrier, mut checked, mut encounters): (
        Res<WorldChocoboCatch>,
        Res<WorldEntranceShuffle>,
        Res<WorldCraterBarrier>,
        MessageWriter<WorldEntranceChecked>,
        ResMut<WorldEncounterState>,
    ),
) {
    // The copies run also while the simulation waits, for example on the
    // dialog of a received item: a change seen in such a frame does not show
    // as changed again in a later frame.
    let state = &mut runtime.state;
    if locks.is_changed() {
        state.entrance_locks = locks.clone();
    }
    if overrides.is_changed() {
        state.destination_overrides = overrides.clone();
    }
    if shuffle.is_changed() {
        state.entrance_shuffle = shuffle.clone();
    }
    if riders.is_changed() {
        state.entrance_riders = riders.clone();
    }
    if zones.is_changed() {
        state.zone_entrances = zones.clone();
    }
    if barrier.is_changed() {
        state.crater_barrier = barrier.clone();
    }
    if simulation.running() {
        runtime.vm.caught_chocobo = catch.caught;
        let state = &mut runtime.state;
        state.entrance_refusal.advance(&mut state.control, &dialogs);
        if let Some((model, rider)) = simulation.completed_vehicle_dismount.take() {
            if let Err(error) = runtime.vm.select_player(&rider) {
                error!("Could not restore landed world rider: {error:#}");
                simulation.fail(&mut next);
                return;
            }
            let restored = simulation
                .actors
                .get(&rider)
                .and_then(|actor| actor.model.as_ref());
            runtime
                .commands
                .audio
                .push(AudioCommand::VehicleMusic(audio::dismount_music(
                    &model, restored,
                )));
            runtime.state.pending_vehicle_dismount = Some(model);
        }
        if let Some(actor) = simulation
            .controlled
            .as_ref()
            .and_then(|id| simulation.actors.get(id))
        {
            environment.evaluate(&actor.position);
        }
        // A chocobo whose release run ended leaves before the script pass.
        if let Some(entity) = chocobo.released.take() {
            if let Err(error) = runtime.release(
                &entity,
                &mut simulation,
                &mut terrain,
                &mut dialog,
                &mut dialogs,
                &mut environment,
                &mut navigation,
                &mut chocobo,
                &mut random.rng,
            ) {
                error!("released world chocobo could not leave: {error:#}");
                simulation.fail(&mut next);
                return;
            }
        }
        if let Err(error) = runtime.tick(
            &mut memory.memory,
            &mut simulation,
            &mut terrain,
            &mut dialog,
            &mut dialogs,
            &mut environment,
            &mut navigation,
            &mut chocobo,
            &mut random.rng,
        ) {
            error!("world script session stopped: {error:#}");
            simulation.fail(&mut next);
            return;
        }
        if let Err(error) = runtime.enter_extra_entrances(
            &mut simulation,
            &mut terrain,
            &mut dialog,
            &mut dialogs,
            &mut environment,
            &mut navigation,
            &mut chocobo,
            &mut random.rng,
        ) {
            error!("world rider entrance, zone entrance or crater barrier failed: {error:#}");
            simulation.fail(&mut next);
            return;
        }
        // Reported in the frame of the request, before the scene leaves for
        // the field and the world state ends.
        for trigger in runtime.state.checked_entrances.drain(..) {
            checked.write(WorldEntranceChecked { trigger });
        }
        if let Some(model) = runtime.state.pending_vehicle_dismount.take() {
            // Walking starts with no danger from driving the buggy.
            if model == WorldModel::Buggy {
                encounters.meter = 0;
            }
            if let Err(error) = runtime.vm.request_model(&model, 5) {
                error!("Could not notify vehicle dismount: {error:#}");
                simulation.fail(&mut next);
                return;
            }
        }
        if runtime.state.shake {
            // Each axis draws one random byte after the script pass.
            simulation.camera.shake = Vec2::new(
                f32::from(random.rng.random::<u8>() & 3) - 2.0,
                f32::from(random.rng.random::<u8>() & 3) - 2.0,
            );
        } else {
            simulation.camera.shake = Vec2::ZERO;
        }
    }
}
