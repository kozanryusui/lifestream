//! Accepts world-to-field requests after world movement and scripts settle.
//!
//! The destination is prepared before fade begins. Fixed ticks then advance the
//! fade, drain exit scripts, and capture memory before field initialization.

use super::handoff;
use crate::{
    audio::WorldAudio,
    navigation::NavigationMode,
    session::WorldSimulation,
    terrain::WorldTerrain,
    vm::{PendingTransition, WorldRuntime},
    WorldArrival, WorldFade, WorldPhase,
};
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_media::audio::StopSound;

use bevy::prelude::*;
use log::error;

/// Retains world exit progress until the application accepts the field handoff.
/// The lifecycle owner creates it and advances script draining in fixed ticks.
#[derive(Resource)]
pub struct WorldFieldExit {
    /// Whether fade or interpreter exit owns the next fixed tick.
    pub phase: FieldExitPhase,
}

/// Orders field exit work after a world scene stops accepting input.
pub enum FieldExitPhase {
    /// World fade advances while physical and dialog clocks remain frozen.
    Fading,
    /// The VM drains exit scripts in bounded passes.
    Draining {
        /// Completed interpreter exit passes.
        passes: usize,
    },
    /// Exit scripts have finished and memory capture can begin.
    Finished,
}

/// Advances the exit fade and requests interpreter exit when the screen is dark.
pub(super) fn advance(
    pending: Option<ResMut<WorldFieldExit>>,
    mut fade: ResMut<WorldFade>,
    mut runtime: ResMut<WorldRuntime>,
    mut commands: Commands,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let Some(mut pending) = pending else { return };
    if !matches!(pending.phase, FieldExitPhase::Fading) {
        return;
    }
    fade.advance();
    if fade.rate != 0 || fade.intensity != 255 {
        return;
    }
    if let Err(error) = runtime.vm.request_exit() {
        error!("world field exit request failed: {error:#}");
        commands.remove_resource::<WorldFieldExit>();
        next.set(WorldPhase::Failed);
        return;
    }
    pending.phase = FieldExitPhase::Draining { passes: 0 };
}

/// Captures world memory before a script-selected world replacement.
pub(super) fn reinitialize(
    stack: Res<State<SceneStack>>,
    state: Option<Res<State<WorldPhase>>>,
    arrival: Option<Res<WorldArrival>>,
    pending: Option<Res<WorldFieldExit>>,
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    navigation: Res<NavigationMode>,
    mut memory: ResMut<GameMemory>,
    mut audio: ResMut<WorldAudio>,
    mut stops: MessageWriter<StopSound>,
    mut commands: Commands,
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
    let Some(PendingTransition::Reinitialize(destination)) = runtime.state.pending_transition
    else {
        return;
    };
    if let Err(error) = handoff::capture(&runtime, &simulation, &terrain, &navigation, &mut memory)
    {
        error!("world reinitialization failed: {error:#}");
        runtime.state.pending_transition = None;
        return;
    }
    if let Some(stop) = audio.release_vehicle() {
        stops.write(stop);
    }
    if let Some(stop) = audio.release_bridge() {
        stops.write(stop);
    }
    simulation.active = false;
    commands.insert_resource(WorldArrival::Field { destination });
}
