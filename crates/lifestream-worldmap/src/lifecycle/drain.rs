//! Advances world exit scripts while the source world remains visible.
//!
//! Fade completion starts interpreter exit work. The transition phase commits
//! the prepared field after a completed drain; a failure ends scene execution.

use super::exit::{FieldExitPhase, WorldFieldExit};
use crate::{
    chocobo::ChocoboSequence, environment::Environment, navigation::NavigationMode,
    session::WorldSimulation, terrain::WorldTerrain, vm::WorldRuntime, WorldDialog, WorldPhase,
};
use lifestream_app::game::{GameMemory, GameRandom};

use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use log::error;

/// Maximum interpreter exit passes in a fixed world tick.
const DRAIN_BATCH: usize = 16;
/// Maximum interpreter exit passes before scene execution fails.
const DRAIN_LIMIT: usize = 1024;

/// Advances exit continuations in the VM phase while physical simulation is frozen.
/// Completion is consumed by the later transition phase in the same fixed tick.
pub(super) fn exit(
    mut commands: Commands,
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
    pending: Option<ResMut<WorldFieldExit>>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let Some(mut pending) = pending else { return };
    let FieldExitPhase::Draining { passes } = &mut pending.phase else {
        return;
    };
    simulation.active = false;
    for _ in 0..DRAIN_BATCH {
        if *passes >= DRAIN_LIMIT {
            error!("world exit did not terminate after {DRAIN_LIMIT} passes");
            commands.remove_resource::<WorldFieldExit>();
            next.set(WorldPhase::Failed);
            return;
        }
        match runtime.tick(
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
            Ok(()) if runtime.vm.exit_complete() => {
                pending.phase = FieldExitPhase::Finished;
                return;
            }
            Ok(()) => *passes += 1,
            Err(error) => {
                error!("world exit script failed: {error:#}");
                commands.remove_resource::<WorldFieldExit>();
                next.set(WorldPhase::Failed);
                return;
            }
        }
    }
}
