//! Starts, runs and ends the chocobo race scene.
//!
//! The scene starts when [`Scene::Minigame`] selects
//! [`Minigame::ChocoboRace`]. It reads the race setup from game memory,
//! loads the assets, builds the simulation and the scene entities. Each
//! fixed frame runs a race frame. When the race ends, the scene writes the
//! rank, the prize and the gil to game memory and requests the return field
//! with a [`FieldEntry`]; the field load ends the scene.

use crate::{
    assets::ChocoboAssets,
    sim::{input, input::ChocoboInput, ChocoboSim},
    view::{self, audio::AudioWriters},
};
use lifestream_app::{
    game::{GameMemory, GameRandom},
    player_input::FixedPlayerInput,
    scene::{FieldEntry, Minigame, MinigameReturn, Scene},
    vfs::VFS,
};
use lifestream_localization::Localization;
use lifestream_minigame_kit::{MinigameRun, Simulation};
use lifestream_render::model::archive::ArchiveStores;

use bevy::prelude::*;
use log::{error, info, warn};

/// Game progress value from which the later prizes appear.
const LATER_DISCS_PROGRESS: u16 = 1000;

/// Returns the scene state of the chocobo race.
pub(crate) fn chocobo_scene() -> Scene {
    Scene::Minigame(Minigame::ChocoboRace)
}

/// Holds the running race.
pub(crate) type ChocoboRun = MinigameRun<ChocoboSim>;

impl Simulation for ChocoboSim {
    fn finished(&self) -> bool {
        ChocoboSim::finished(self)
    }
}

/// Loads the assets, builds the race and spawns the scene entities.
///
/// A load failure returns to the field at once without results.
pub(crate) fn enter(
    mut commands: Commands,
    mut random: ResMut<GameRandom>,
    vfs: Res<VFS>,
    text: Res<Localization>,
    mut memory: ResMut<GameMemory>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: ArchiveStores,
    mut entries: MessageWriter<FieldEntry>,
    mut writers: AudioWriters,
) {
    let setup = memory.memory.take_chocobo_race_setup();
    info!(
        "Starting the chocobo race on the {:?} course (class {:?}, rides: {}, direct: {})",
        setup.course, setup.class, setup.player_rides, setup.direct
    );
    let assets = match ChocoboAssets::load(&vfs.vfs, &setup, &mut stores) {
        Ok(assets) => assets,
        Err(cause) => {
            error!("Chocobo race assets do not load: {cause:#}");
            view::audio::reset_channels(&mut writers);
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let later_discs = memory.memory.game_moment() >= LATER_DISCS_PROGRESS;
    let sim = ChocoboSim::new(
        &text.language,
        &text.game.chocobo,
        setup,
        &assets.course,
        memory.memory.gil(),
        later_discs,
        |instance| assets.object_frames(instance),
        &mut random.rng,
    );
    let run = ChocoboRun::new(sim);
    view::spawn(
        &mut commands,
        chocobo_scene(),
        &assets,
        &run,
        &mut stores.meshes,
        &mut stores.materials,
    );
    commands.insert_resource(run);
    commands.insert_resource(assets);
}

/// Runs a race frame with the fixed-frame player input.
pub(crate) fn tick(
    If(mut run): If<ResMut<ChocoboRun>>,
    input: Res<FixedPlayerInput>,
    mut random: ResMut<GameRandom>,
) {
    if run.returned {
        return;
    }
    // Menu, assist, start and L2 count on the frame they are pressed; the
    // other buttons count while held.
    let edge = input::MENU | input::ASSIST | input::START | input::L2;
    let bits = (input.held_pad() & !edge) | (input.pressed_pad() & edge);
    run.sim.tick(ChocoboInput { bits }, &mut random.rng);
}

/// Writes the results, restores the sound channels and requests the return
/// field after the race ends.
///
/// The music stops before the return request, so the return field's init
/// script can start its own music again.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<ChocoboRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
    mut writers: AudioWriters,
) {
    if !run.complete() {
        return;
    }
    let sim = &run.sim;
    memory.memory.set_chocobo_rank(sim.rank_result);
    if let Some(prize) = sim.prize {
        memory.memory.set_chocobo_prize(prize);
    }
    memory.memory.set_gil(sim.gil);
    info!(
        "Chocobo race ended: player rank {}, prize {:?}",
        u16::from(sim.rank_result) + 1,
        sim.prize
    );
    view::audio::reset_channels(&mut writers);
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Chocobo race ended without a return field"),
    }
}

/// Drops the race when the scene ends.
pub(crate) fn exit(mut commands: Commands) {
    commands.remove_resource::<ChocoboAssets>();
}
