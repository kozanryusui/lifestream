//! Starts a minigame from the startup field for development runs.
//!
//! With [`StartupMinigame`], the application waits until the startup field is
//! ready, writes the game setup to game memory as the field scripts do and
//! sends the field's own minigame request. The minigame returns to the
//! startup field.

use lifestream_app::game::GameMemory;
use lifestream_app::scene::{FieldSpawn, Minigame, Scene};
use lifestream_field::{
    map::{minigame::FieldMinigameMessage, FieldMapList},
    FieldPhase,
};

use bevy::prelude::*;
use lifestream_formats::minigame::{bike::BikeMode, chocobo::ChocoboCourseId};
use lifestream_state::{
    ChocoboJockey, ChocoboRaceClass, ChocoboRaceSetup, ChocoboRunnerStats, CondorShopUnlocks,
};
use log::{error, info};

/// Selects a minigame run that starts once the startup field is ready.
#[derive(Resource, Debug, Clone)]
pub struct StartupMinigame {
    /// Minigame and its setup.
    pub game: StartupGame,
    /// Startup field archive name; the minigame returns to it.
    pub field: String,
}

/// Names a minigame and the setup that the field scripts write before it starts.
#[derive(Debug, Clone)]
pub enum StartupGame {
    /// Bike course.
    Bike(BikeMode),
    /// Chocobo race with the race setup of the development run.
    ChocoboRace(ChocoboStartup),
    /// Speed Square ride; it has no setup.
    SpeedSquare,
    /// Icicle Inn snowboard descent; it has no setup.
    SnowboardIcicle,
    /// Gold Saucer snowboard game with the rider selector byte.
    SnowboardGoldSaucer(u8),
    /// Submarine mission: `0` story, `1..=5` Gold Saucer.
    Submarine(u8),
    /// Fort Condor battle `0..=6` with the shop unlocks and the party gil
    /// for unit purchases.
    FortCondor {
        /// Battle number.
        battle: u8,
        /// Shop units that the story has unlocked.
        unlocks: CondorShopUnlocks,
        /// Party gil.
        gil: u32,
    },
}

/// Selects the chocobo race setup of a development run.
#[derive(Debug, Clone, Copy)]
pub enum ChocoboStartup {
    /// Watched class C race with the ticket and result screens, as the
    /// `crcin_1` ticket counter (`cg1`) sets it up on its short course draw.
    Watch,
    /// Ridden race on the short course without screens, as the Corel Prison
    /// escape in `crcin_2` sets it up before game progress 1000.
    Ride,
    /// Watched class A race on the long course with the ticket and result
    /// screens and the runner stats of [`Self::Watch`].
    WatchLong,
}

impl ChocoboStartup {
    /// Returns the race setup that the field scripts write.
    fn setup(&self) -> ChocoboRaceSetup {
        match self {
            Self::WatchLong => ChocoboRaceSetup {
                course: ChocoboCourseId::Long,
                class: ChocoboRaceClass::A,
                ..Self::Watch.setup()
            },
            Self::Watch => ChocoboRaceSetup {
                course: ChocoboCourseId::Short,
                direct: false,
                player_rides: false,
                jockey: ChocoboJockey::Cloud,
                rival: false,
                class: ChocoboRaceClass::C,
                player: ChocoboRunnerStats {
                    name: [0; 6],
                    dash_speed: 3500,
                    run_speed: 3000,
                    acceleration: 50,
                    cooperation: 100,
                    intelligence: 100,
                    color: 0,
                    record_byte: 0,
                    stamina: 4000,
                },
            },
            Self::Ride => ChocoboRaceSetup {
                course: ChocoboCourseId::Short,
                direct: true,
                player_rides: false,
                jockey: ChocoboJockey::Cloud,
                rival: false,
                class: ChocoboRaceClass::B,
                player: ChocoboRunnerStats {
                    name: [0; 6],
                    dash_speed: 3000,
                    run_speed: 2200,
                    acceleration: 50,
                    cooperation: 50,
                    intelligence: 50,
                    color: 0,
                    record_byte: 0,
                    stamina: 3200,
                },
            },
        }
    }
}

/// Registers the startup request.
pub(super) fn configure(app: &mut App) {
    app.add_systems(
        Update,
        start
            .run_if(resource_exists::<StartupMinigame>)
            .run_if(in_state(FieldPhase::Ready))
            .run_if(in_state(Scene::Field)),
    );
}

/// Writes the setup and requests the startup minigame from the ready startup field.
fn start(
    mut commands: Commands,
    request: Res<StartupMinigame>,
    map_list: Res<FieldMapList>,
    mut memory: ResMut<GameMemory>,
    mut messages: MessageWriter<FieldMinigameMessage>,
) {
    commands.remove_resource::<StartupMinigame>();
    let map_id = match map_list.map_id_for_field_name(&request.field) {
        Ok(map_id) => map_id,
        Err(cause) => {
            error!(
                "Startup minigame cannot return to {}: {cause}",
                request.field
            );
            return;
        }
    };
    info!(
        "Starting the {:?} minigame from field {}",
        request.game, request.field
    );
    let game = match &request.game {
        StartupGame::Bike(mode) => {
            memory.memory.set_bike_mode(mode);
            Minigame::Bike
        }
        StartupGame::ChocoboRace(startup) => {
            memory.memory.set_chocobo_race_setup(&startup.setup());
            Minigame::ChocoboRace
        }
        StartupGame::SpeedSquare => Minigame::SpeedSquare,
        StartupGame::SnowboardIcicle => Minigame::SnowboardIcicle,
        StartupGame::SnowboardGoldSaucer(rider) => {
            memory.memory.set_snowboard_rider(*rider);
            Minigame::SnowboardGoldSaucer
        }
        StartupGame::Submarine(mission) => {
            memory.memory.set_submarine_mission(*mission);
            Minigame::Submarine
        }
        StartupGame::FortCondor {
            battle,
            unlocks,
            gil,
        } => {
            memory.memory.set_condor_battle(*battle);
            memory.memory.set_condor_shop_unlocks(unlocks);
            memory.memory.set_gil(*gil);
            Minigame::FortCondor
        }
    };
    messages.write(FieldMinigameMessage {
        game,
        map_id,
        spawn: FieldSpawn {
            x: 0,
            y: 0,
            walkmesh: 0,
            direction: 0,
        },
    });
}
