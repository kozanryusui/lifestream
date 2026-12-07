//! Starts, runs and ends the bike scene.
//!
//! The scene starts when [`Scene::Minigame`] selects [`Minigame::Bike`]. It
//! reads the course selector from game memory, loads the assets, builds the
//! simulation and the scene entities and starts the music. Each fixed frame
//! runs a simulation frame. When the run ends, the scene writes the results
//! to game memory and requests the return field with a [`FieldEntry`]; the
//! field load ends the scene.

use crate::{
    assets::{AssetStores, BikeAssets},
    sim::{input::BikeInput, BikeSim},
    view::{self, audio::AudioWriters},
};
use lifestream_app::{
    game::{GameMemory, GameRandom},
    player_input::{FixedPlayerInput, InputButton},
    scene::{FieldEntry, Minigame, MinigameReturn, Scene},
    vfs::VFS,
};
use lifestream_media::audio::AudioCommandMessage;
use lifestream_minigame_kit::{MinigameRun, Simulation};

use bevy::prelude::*;
use lifestream_formats::minigame::bike::BikeMode;
use log::{error, info, warn};

/// Music id of the bike theme (`chase`).
const MUSIC: u16 = 38;

/// Returns the scene state of the bike minigame.
pub(crate) fn bike_scene() -> Scene {
    Scene::Minigame(Minigame::Bike)
}

/// Holds the running bike simulation.
pub(crate) type BikeRun = MinigameRun<BikeSim>;

impl Simulation for BikeSim {
    fn finished(&self) -> bool {
        self.finished
    }
}

/// Loads the assets, builds the run and spawns the scene entities.
///
/// A load failure returns to the field at once without results.
pub(crate) fn enter(
    mut commands: Commands,
    vfs: Res<VFS>,
    memory: Res<GameMemory>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: AssetStores,
    mut audio: MessageWriter<AudioCommandMessage>,
    mut entries: MessageWriter<FieldEntry>,
) {
    let mode = memory.memory.bike_mode();
    let name = match mode {
        BikeMode::Story => "story",
        BikeMode::GBike => "G-Bike",
    };
    info!("Starting bike minigame on the {name} course");
    let assets = match BikeAssets::load(&vfs.vfs, &mode, &mut stores) {
        Ok(assets) => assets,
        Err(cause) => {
            error!("Bike minigame assets do not load: {cause:#}");
            audio.write(AudioCommandMessage::StopMusic);
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let sim = BikeSim::new(&assets.data, mode, memory.memory.bike_best_score());
    view::spawn(
        &mut commands,
        bike_scene(),
        &assets,
        &sim,
        &mut stores.meshes,
    );
    audio.write(AudioCommandMessage::PlayMusic { track: MUSIC });
    commands.insert_resource(BikeRun::new(sim));
    commands.insert_resource(assets);
}

/// Runs a simulation frame with the fixed-frame player input.
pub(crate) fn tick(
    If(mut run): If<ResMut<BikeRun>>,
    input: Res<FixedPlayerInput>,
    mut random: ResMut<GameRandom>,
) {
    if run.returned {
        return;
    }
    let input = BikeInput {
        ok: input.was_pressed(InputButton::Ok),
        switch: input.was_pressed(InputButton::Switch),
        up: input.is_held(InputButton::Up),
        down: input.is_held(InputButton::Down),
        left: input.is_held(InputButton::Left),
        right: input.is_held(InputButton::Right),
    };
    run.sim.tick(&input, &mut random.rng);
}

/// Writes the results, stops the music, restores the sound channels and
/// requests the return field after the run ends.
///
/// The music stops before the return request, so the return field's init
/// script can start its own music again.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<BikeRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
    mut writers: AudioWriters,
) {
    if !run.complete() {
        return;
    }
    let sim = &run.sim;
    if sim.mode == BikeMode::GBike {
        let best = sim.best.max(sim.score);
        // A score below zero wraps into the 16-bit store.
        memory.memory.set_bike_scores(sim.score as u16, best as u16);
        info!("G-Bike run ended with score {} (best {best})", sim.score);
    } else {
        let ratios = sim.party.record_ratios();
        memory.memory.set_bike_hp_ratios(&ratios);
        info!("Bike run ended with HP ratios {ratios:?}");
    }
    view::audio::reset_channels(&mut writers);
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Bike minigame ended without a return field"),
    }
}

/// Drops the run when the scene ends.
pub(crate) fn exit(mut commands: Commands) {
    commands.remove_resource::<BikeAssets>();
}
