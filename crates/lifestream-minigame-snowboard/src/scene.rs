//! Starts, runs and ends the snowboard scenes.
//!
//! The scene starts when [`Scene::Minigame`] selects
//! [`Minigame::SnowboardIcicle`] or [`Minigame::SnowboardGoldSaucer`]. It
//! reads the records and the rider from game memory, loads the assets and
//! builds the run and the scene entities. Each fixed tick, at 60 ticks per
//! second, runs a run tick. When the run ends, the scene writes the records
//! (Gold Saucer) or the exit route (Icicle Inn) and requests the return
//! field with a [`FieldEntry`].

use crate::{
    assets::SnowboardAssets,
    data,
    sim::{layout::HudLayout, records::Records, sound::Sound, SnowboardSim},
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
use lifestream_localization::Localization;
use lifestream_state::SnowboardRecords;
use log::{error, info, warn};
use std::time::Duration;

/// Fixed tick of the run: 1/60 second.
pub(crate) const RUN_TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Returns the Icicle Inn and the Gold Saucer scene states.
pub(crate) fn snowboard_scenes() -> [Scene; 2] {
    [
        Scene::Minigame(Minigame::SnowboardIcicle),
        Scene::Minigame(Minigame::SnowboardGoldSaucer),
    ]
}

/// Holds the running snowboard run.
pub(crate) type SnowboardRun = MinigameRun<SnowboardSim>;

impl Simulation for SnowboardSim {
    fn finished(&self) -> bool {
        self.finished
    }
}

/// Loads the assets, builds the run and spawns the scene entities.
///
/// A load failure returns to the field at once without results.
#[allow(clippy::too_many_arguments)]
pub(crate) fn enter(
    mut commands: Commands,
    vfs: Res<VFS>,
    scene: Res<State<Scene>>,
    memory: Res<GameMemory>,
    text: Res<Localization>,
    destination: Option<Res<MinigameReturn>>,
    mut stores: ArchiveStores,
    mut entries: MessageWriter<FieldEntry>,
) {
    let story = *scene.get() == Scene::Minigame(Minigame::SnowboardIcicle);
    info!("Starting the snowboard run (story: {story})");
    let assets = match SnowboardAssets::load(&vfs.vfs, story, &mut stores) {
        Ok(assets) => assets,
        Err(cause) => {
            error!("Snowboard assets do not load: {cause:#}");
            if let Some(destination) = destination {
                destination.send(&mut commands, &mut entries);
            }
            return;
        }
    };
    let rider_index = match memory.memory.snowboard_rider() {
        2 => 1,
        8 => 2,
        _ => 0,
    };
    let saved = memory.memory.snowboard_records();
    let records = Records::new(saved.best_times, saved.best_scores);
    let run = SnowboardRun {
        sim: SnowboardSim::new(
            &text.game.snowboard,
            HudLayout::of(&text.language),
            story,
            rider_index,
            records,
        ),
        returned: false,
    };
    view::spawn(
        &mut commands,
        scene.get().clone(),
        &assets,
        &mut stores.meshes,
    );
    commands.insert_resource(run);
    commands.insert_resource(assets);
}

/// Runs a run tick with the held and the new buttons.
pub(crate) fn tick(
    If(mut run): If<ResMut<SnowboardRun>>,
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

/// Writes the results and requests the return field after the run ends.
///
/// The Gold Saucer stores the records and stops the music; the Icicle Inn
/// descent stores the exit route of its last course and mutes the music.
pub(crate) fn finish(
    mut commands: Commands,
    If(mut run): If<ResMut<SnowboardRun>>,
    destination: Option<Res<MinigameReturn>>,
    mut memory: ResMut<GameMemory>,
    mut entries: MessageWriter<FieldEntry>,
) {
    if !run.complete() {
        return;
    }
    if run.sim.run.story {
        let route = usize::try_from(run.sim.track.course)
            .ok()
            .and_then(|course| data::STORY_EXIT_ROUTES.get(course))
            .copied()
            .unwrap_or(0);
        memory.memory.set_snowboard_exit_route(route);
        run.sim.sounds.push(Sound::MusicVolume(0));
        info!("Snowboard descent ended: exit route {route}");
    } else {
        let records = SnowboardRecords {
            best_times: run.sim.records.best_times,
            best_scores: run.sim.records.best_scores,
        };
        memory.memory.set_snowboard_records(&records);
        run.sim.sounds.push(Sound::StopMusic);
        info!("Snowboard game ended: {records:?}");
    }
    match destination {
        Some(destination) => destination.send(&mut commands, &mut entries),
        None => warn!("Snowboard run ended without a return field"),
    }
}

/// Drops the run assets and restores the sound channels when the scene ends.
pub(crate) fn exit(mut commands: Commands, mut writers: AudioWriters) {
    commands.remove_resource::<SnowboardAssets>();
    view::audio::reset_channels(&mut writers);
}
