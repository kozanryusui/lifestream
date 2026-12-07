//! Starts, runs and ends the Fort Condor scene.
//!
//! The scene starts when [`Scene::Minigame`] selects
//! [`Minigame::FortCondor`]. It reads the battle, the battle flags and the
//! party gil from game memory, loads the assets and builds the battle. Each
//! fixed tick, at 60 ticks per second, runs a battle tick. When
//! the battle ends, the scene writes the results and the gil to game memory
//! and requests the return field with a [`FieldEntry`].
//!
//! [`Scene::Minigame`]: lifestream_app::scene::Scene::Minigame
//! [`Minigame::FortCondor`]: lifestream_app::scene::Minigame::FortCondor

use crate::{
    assets::{CondorAssets, CondorTables},
    sim::CondorSim,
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
use lifestream_state::CondorResults;
use log::{error, info, warn};
use std::time::Duration;

/// Fixed tick of the battle: 1/60 second.
pub(crate) const BATTLE_TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Holds the running battle.
pub(crate) type CondorRun = MinigameRun<CondorSim>;

impl Simulation for CondorSim {
    fn finished(&self) -> bool {
        CondorSim::finished(self)
    }
}

/// Loads the assets, builds the battle and spawns the scene entities.
///
/// A load failure returns to the field at once without results.
pub(crate) fn enter(
    mut commands: Commands,
    mut random: ResMut<GameRandom>,
    vfs: Res<VFS>,
    memory: Res<GameMemory>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: ArchiveStores,
    mut entries: MessageWriter<FieldEntry>,
) {
    let battle = memory.memory.condor_battle();
    let unlocks = memory.memory.condor_shop_unlocks();
    let gil = memory.memory.gil();
    info!("Starting the Fort Condor battle {battle} ({unlocks:?}, gil {gil})");
    let loaded = CondorTables::load(&vfs.vfs).and_then(|tables| {
        CondorAssets::load(&vfs.vfs, &mut stores).map(|assets| (tables, assets))
    });
    let (tables, assets) = match loaded {
        Ok(loaded) => loaded,
        Err(cause) => {
            error!("Fort Condor assets do not load: {cause:#}");
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let focal_length = tables.camera.focal_length;
    let sim = CondorSim::new(
        tables.data,
        tables.walkmesh.triangles,
        tables.camera.focal_length,
        battle,
        unlocks,
        gil,
        &mut random.rng,
    );
    view::spawn(
        &mut commands,
        Scene::Minigame(Minigame::FortCondor),
        focal_length,
    );
    commands.insert_resource(CondorRun::new(sim));
    commands.insert_resource(assets);
}

/// Runs a battle tick with the held and the new buttons.
pub(crate) fn tick(
    If(mut run): If<ResMut<CondorRun>>,
    input: Res<FixedPlayerInput>,
    mut random: ResMut<GameRandom>,
) {
    if run.returned {
        return;
    }
    let held = u32::from(input.held_pad());
    let pressed = u32::from(input.pressed_pad());
    run.sim.tick(held, pressed, &mut random.rng);
}

/// Writes the results and the gil and requests the return field after the
/// battle ends.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<CondorRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
) {
    if !run.complete() {
        return;
    }
    let sim = &run.sim;
    let results = CondorResults {
        units_alive: sim.units_alive as u8,
        enemies_defeated: (sim.enemies_spawned as u8).wrapping_sub(sim.enemies_alive as u8),
        defeat: sim.defeat(),
        enemies_alive: sim.enemies_alive as u8,
    };
    memory.memory.set_condor_results(&results);
    memory.memory.set_gil(u32::try_from(sim.gil).unwrap_or(0));
    info!("Fort Condor battle ended: {results:?}, gil {}", sim.gil);
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Fort Condor battle ended without a return field"),
    }
}

/// Drops the battle assets and restores the sound channels when the scene ends.
pub(crate) fn exit(mut commands: Commands, mut writers: AudioWriters) {
    commands.remove_resource::<CondorAssets>();
    view::audio::reset_channels(&mut writers);
}
