//! Starts, runs and ends the Speed Square scene.
//!
//! The scene starts when [`Scene::Minigame`] selects
//! [`Minigame::SpeedSquare`]. It loads the assets, builds the ride and the
//! scene entities. Each fixed tick, at 60 ticks per second, runs a ride tick.
//! When the ride ends, the scene writes the score to game memory and requests
//! the return field with a [`FieldEntry`].

use crate::{
    assets::CoasterAssets,
    sim::{input, input::CoasterInput, CoasterSim},
    view::{self, audio::AudioWriters},
};
use lifestream_app::{
    game::{GameMemory, GameRandom},
    player_input::FixedPlayerInput,
    scene::{FieldEntry, Minigame, MinigameReturn, Scene},
    vfs::VFS,
};
use lifestream_minigame_kit::{MinigameRun, Simulation};
use lifestream_render::model::archive::ArchiveStores;

use bevy::prelude::*;
use log::{error, info, warn};
use std::time::Duration;

/// Fixed tick of the ride: 1/60 second.
pub(crate) const RIDE_TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Returns the scene state of Speed Square.
pub(crate) fn coaster_scene() -> Scene {
    Scene::Minigame(Minigame::SpeedSquare)
}

/// Holds the running ride.
pub(crate) type CoasterRun = MinigameRun<CoasterSim>;

impl Simulation for CoasterSim {
    fn finished(&self) -> bool {
        CoasterSim::finished(self)
    }
}

/// Loads the assets, builds the ride and spawns the scene entities.
///
/// A load failure returns to the field at once without a score.
pub(crate) fn enter(
    mut commands: Commands,
    vfs: Res<VFS>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: ArchiveStores,
    mut entries: MessageWriter<FieldEntry>,
    mut writers: AudioWriters,
) {
    info!("Starting the Speed Square ride");
    let assets = match CoasterAssets::load(&vfs.vfs, &mut stores) {
        Ok(assets) => assets,
        Err(cause) => {
            error!("Speed Square assets do not load: {cause:#}");
            view::audio::reset_channels(&mut writers);
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let run = CoasterRun::new(CoasterSim::new(assets.data.clone()));
    view::spawn(&mut commands, coaster_scene(), &assets, &mut stores.meshes);
    commands.insert_resource(run);
    commands.insert_resource(assets);
}

/// Runs a ride tick with the held buttons.
pub(crate) fn tick(
    If(mut run): If<ResMut<CoasterRun>>,
    input: Res<FixedPlayerInput>,
    mut random: ResMut<GameRandom>,
) {
    if run.returned {
        return;
    }
    // The ride reads the directions, OK and start while held.
    let used = input::UP | input::DOWN | input::LEFT | input::RIGHT | input::OK | input::START;
    let bits = u32::from(input.held_pad()) & used;
    run.sim.tick(&CoasterInput { bits }, &mut random.rng);
}

/// Writes the score, restores the sound channels and requests the return
/// field after the ride ends.
///
/// The music stops before the return request, so the return field's init
/// script can start its own music again.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<CoasterRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
    mut writers: AudioWriters,
) {
    if !run.complete() {
        return;
    }
    run.sim.end_sounds();
    let score = run.sim.result();
    memory.memory.set_coaster_score(score);
    info!("Speed Square ride ended: score {score}");
    view::audio::reset_channels(&mut writers);
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Speed Square ride ended without a return field"),
    }
}

/// Drops the ride assets when the scene ends.
pub(crate) fn exit(mut commands: Commands) {
    commands.remove_resource::<CoasterAssets>();
}
