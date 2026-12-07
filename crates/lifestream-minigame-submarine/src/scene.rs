//! Starts, runs and ends the submarine scene.
//!
//! The scene starts when [`Scene::Minigame`] selects
//! [`Minigame::Submarine`]. It reads the mission from game memory, loads the
//! HUD sheets and builds the run and the scene entities. Each 30 Hz fixed
//! tick runs a run tick; the original module paces itself to the same rate.
//! When the run ends, the scene writes the result to game memory and
//! requests the return field with a [`FieldEntry`].

use crate::{
    assets::SubmarineAssets,
    sim::SubmarineSim,
    view::{
        self,
        audio::{AudioWriters, WarningVoice},
    },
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

/// Holds the running submarine mission.
pub(crate) type SubmarineRun = MinigameRun<SubmarineSim>;

impl Simulation for SubmarineSim {
    fn finished(&self) -> bool {
        self.finished
    }
}

/// Loads the assets, builds the run and spawns the scene entities.
///
/// A load failure returns to the field at once without a result.
pub(crate) fn enter(
    mut commands: Commands,
    mut random: ResMut<GameRandom>,
    vfs: Res<VFS>,
    memory: Res<GameMemory>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: ArchiveStores,
    mut entries: MessageWriter<FieldEntry>,
) {
    let mission = usize::from(memory.memory.submarine_mission());
    info!("Starting the submarine mission {mission}");
    let assets = match SubmarineAssets::load(&vfs.vfs, &mut stores) {
        Ok(assets) => assets,
        Err(cause) => {
            error!("Submarine assets do not load: {cause:#}");
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let run = SubmarineRun {
        sim: SubmarineSim::new(mission, &vfs.vfs.language, &mut random.rng),
        returned: false,
    };
    view::spawn(
        &mut commands,
        Scene::Minigame(Minigame::Submarine),
        &assets,
        &mut stores.meshes,
    );
    commands.insert_resource(run);
    commands.insert_resource(assets);
}

/// Runs a run tick with the held and the new buttons.
pub(crate) fn tick(If(mut run): If<ResMut<SubmarineRun>>, input: Res<FixedPlayerInput>) {
    if run.returned {
        return;
    }
    let held = u32::from(input.held_pad());
    let pressed = u32::from(input.pressed_pad());
    run.sim.tick(held, pressed);
}

/// Writes the result and requests the return field after the run ends.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<SubmarineRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
) {
    if !run.complete() {
        return;
    }
    let success = run.sim.success();
    memory.memory.set_submarine_result(success);
    info!("Submarine mission ended: {:?}", run.sim.outcome);
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Submarine mission ended without a return field"),
    }
}

/// Drops the run and restores the sound channels when the scene ends.
pub(crate) fn exit(
    mut commands: Commands,
    mut writers: AudioWriters,
    warning: Query<(Entity, &mut WarningVoice, Option<&mut AudioSink>)>,
) {
    commands.remove_resource::<SubmarineAssets>();
    view::audio::reset_channels(&mut writers, &mut commands, &warning);
}
