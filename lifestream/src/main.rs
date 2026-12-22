//! Main executable for the Lifestream game.
//!
//! The binary starts Bevy and loads data through the virtual file system.
//! Normal startup shows the attract sequence before New Game and Continue.
//! Selecting New Game requests field gameplay. Startup save loading enters
//! its saved field or world scene.

#[cfg(feature = "dev-tools")]
use lifestream::dev_tools::{self, DevArgs};
use lifestream::{
    save::{
        AutosaveFolder, LoadSavePath, NativeSaveDirectory, SavePlugin, StartupDiscOverride,
        StartupFieldLoad, StartupNativeLoad,
    },
    ui::UiPlugin,
    ChocoboStartup, IntegrationPlugin, StartupCredits, StartupEncounter, StartupGame,
    StartupMinigame,
};
use lifestream_api::StreamApiPlugin;
use lifestream_app::game::GamePlugin;
use lifestream_app::language::LanguagePlugin;
use lifestream_app::player_input::PlayerInputPlugin;
use lifestream_app::state::{AppState, AppStatePlugin};
use lifestream_app::vfs::{VFSPlugin, VFSRequestLoad};
use lifestream_battle::BattlePlugin;
use lifestream_battle_visuals::BattleVisualsPlugin;
use lifestream_credits::{AttractPlugin, CreditsEnd, CreditsPlugin, SkipIntro};
use lifestream_field::FieldPlugin;
use lifestream_media::audio::LifestreamAudioPlugin;
use lifestream_menu::{title::MainScreenPlugin, GameMenuPlugin};
use lifestream_minigame_bike::BikePlugin;
use lifestream_minigame_chocobo::ChocoboPlugin;
use lifestream_minigame_coaster::CoasterPlugin;
use lifestream_minigame_condor::CondorPlugin;
use lifestream_minigame_snowboard::SnowboardPlugin;
use lifestream_minigame_submarine::SubmarinePlugin;
use lifestream_randomizer::RandomizerPlugin;
use lifestream_render::graphics::{FixedStartupWindow, GraphicsPlugin};
use lifestream_worldmap::WorldPlugin;

use anyhow::{bail, Result};
use bevy::ecs::{error::error as log_system_error, message::MessageWriter};
use bevy::{
    prelude::*,
    window::{PresentMode, WindowResolution},
    winit::WinitSettings,
};
use clap::Parser;
use lifestream_formats::minigame::bike::BikeMode;
use lifestream_state::CondorShopUnlocks;
use std::{path::PathBuf, process};

/// Command-line arguments for the `lifestream` executable.
#[derive(Parser, Debug)]
#[command(about, long_about = None)]
struct Args {
    /// Path to the game installation or data root.
    ///
    /// Without a path, the game uses the installation of the last successful
    /// start, then the default Steam installations.
    #[arg(value_name = "GAME_PATH")]
    path: Option<PathBuf>,
    /// Presents frames without display synchronization.
    ///
    /// The default presentation has no fixed frame-rate cap and follows the
    /// display refresh rate through vsync. Without vsync the main thread renders
    /// as fast as it can and uses a full CPU core, so this is for frame-timing
    /// tests.
    #[arg(long)]
    no_vsync: bool,
    /// Folder where map-transition autosaves are written.
    #[arg(long, value_name = "FOLDER")]
    autosave: Option<PathBuf>,
    /// Directory containing native save00.ff7 through save09.ff7 containers.
    ///
    /// Defaults to `saves` in the user data directory, such as
    /// `~/.local/share/lifestream/saves` on Linux.
    #[arg(long, value_name = "DIRECTORY")]
    save_dir: Option<PathBuf>,
    /// Autosave file loaded during startup instead of showing the main screen.
    #[arg(long, value_name = "PATH")]
    load_save: Option<PathBuf>,
    /// Field archive loaded during startup instead of showing the main screen.
    #[arg(long, value_name = "FIELD")]
    field: Option<String>,
    /// Native save slot loaded during startup, as `<path>:<slot>` with slots counted from 1.
    #[arg(long, value_name = "PATH:SLOT", value_parser = parse_native_load, conflicts_with_all = ["load_save", "field"])]
    load_native: Option<(PathBuf, usize)>,
    /// Starts a battle with the formation once the field or world map runs; repeat for later battles.
    #[arg(long, value_name = "FORMATION", value_parser = clap::value_parser!(u16).range(0..1024))]
    encounter: Vec<u16>,
    /// Initial windowed size in physical pixels, as `<width>x<height>`.
    ///
    /// The window ignores the display scale, so the size matches screen captures.
    /// The size replaces the display mode, aspect ratio and resolution
    /// preferences until they are changed in Options, and the game uses the
    /// whole window.
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = parse_window_size)]
    window_size: Option<(u32, u32)>,
    /// Startup walkmesh triangle id used with `--field`.
    #[arg(long, value_name = "ID", requires = "field")]
    walkmesh: Option<u16>,
    /// Starts a minigame once the startup field is ready: `bike`, `g-bike`,
    /// `chocobo` (watched Gold Saucer race with tickets), `chocobo-ride`
    /// (Corel Prison escape race), `chocobo-long` (watched class A race on
    /// the long course), `speed-square` (Speed Square ride), `snowboard`
    /// (Icicle Inn descent) or `snowboard-gs`, `snowboard-gs-tifa` and
    /// `snowboard-gs-cid` (Gold Saucer snowboard game with Cloud, Tifa or
    /// Cid), `submarine` (Junon chase), `submarine-gs` (first Gold Saucer
    /// submarine mission), `condor` (first Fort Condor battle with 3000 gil)
    /// or `condor-final` (last Fort Condor battle with every shop unit and
    /// 10000 gil).
    #[arg(long, value_name = "GAME", value_parser = parse_minigame, requires = "field")]
    minigame: Option<StartupGame>,
    /// Startup current disc selector used with `--field` or `--load-save`.
    #[arg(long, value_name = "ID", value_parser = parse_startup_disc)]
    disc: Option<u8>,
    /// Starts the ending movies and credits in place of the title.
    #[arg(long, conflicts_with_all = ["load_save", "field", "load_native"])]
    credits: bool,
    /// Opens New Game and Continue without the startup attract sequence.
    #[arg(long)]
    skip_intro: bool,
    /// Closes the application after the ending credits, as the original does,
    /// instead of returning to the title.
    #[arg(long)]
    credits_quit: bool,
    /// Development tool options.
    #[cfg(feature = "dev-tools")]
    #[command(flatten)]
    dev: DevArgs,
}

/// Runtime configuration from command-line arguments.
#[derive(Resource, Debug)]
struct AppConfig {
    /// Game installation or data root; `None` probes the stored and default installations.
    vfs_path: Option<PathBuf>,
}

/// Starts the Lifestream game executable.
fn main() -> Result<()> {
    let args = Args::parse();
    if args.disc.is_some() && args.field.is_none() && args.load_save.is_none() {
        bail!("--disc requires --field or --load-save");
    }
    setup_logger()?;

    let mut app = App::new();
    // Bevy's default handler panics on system errors without a severity, and
    // release builds abort on panic. Logging keeps the game running when a
    // system fails to load or apply data.
    app.set_error_handler(log_system_error);
    app.add_plugins(
        DefaultPlugins
            .set(ImagePlugin::default_nearest())
            .set(WindowPlugin {
                primary_window: Some(Window {
                    // A scale factor of 1 makes the requested size physical pixels, so
                    // display scaling cannot enlarge the window past the screen.
                    // Without a command-line size, the graphics preferences
                    // replace this size before the first frame.
                    resolution: WindowResolution::from(args.window_size.unwrap_or((640, 448)))
                        .with_scale_factor_override(1.0),
                    present_mode: if args.no_vsync {
                        PresentMode::AutoNoVsync
                    } else {
                        PresentMode::AutoVsync
                    },
                    title: "Lifestream".to_string(),
                    // Options sets the size, so the window keeps the selected aspect ratio.
                    resizable: false,
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(WinitSettings::game())
    .insert_resource(AppConfig {
        vfs_path: args.path,
    });
    if args.window_size.is_some() {
        app.insert_resource(FixedStartupWindow);
    }

    if let Some(folder) = args.autosave {
        app.insert_resource(AutosaveFolder { folder });
    }
    app.insert_resource(match args.save_dir {
        Some(path) => NativeSaveDirectory { path },
        None => NativeSaveDirectory::default(),
    });
    if let Some(path) = args.load_save {
        app.insert_resource(LoadSavePath { path });
    }
    if let Some(field_name) = args.field.clone() {
        app.insert_resource(StartupFieldLoad {
            field_name,
            walkmesh: args.walkmesh,
        });
    }
    if let (Some(minigame), Some(field)) = (&args.minigame, &args.field) {
        app.insert_resource(StartupMinigame {
            game: minigame.clone(),
            field: field.clone(),
        });
    }
    if args.credits {
        app.insert_resource(StartupCredits);
    }
    if args.skip_intro {
        app.insert_resource(SkipIntro);
    }
    if args.credits_quit {
        app.insert_resource(CreditsEnd::Quit);
    }
    if let Some(disc) = args.disc {
        app.insert_resource(StartupDiscOverride { disc });
    }
    if let Some((path, slot)) = args.load_native {
        app.insert_resource(StartupNativeLoad { path, slot });
    }
    if !args.encounter.is_empty() {
        app.insert_resource(StartupEncounter {
            formations: args.encounter,
        });
    }
    #[cfg(feature = "dev-tools")]
    dev_tools::install(&mut app, args.dev)?;

    app.add_plugins(AppStatePlugin)
        .add_plugins(VFSPlugin)
        .add_plugins(PlayerInputPlugin)
        .add_plugins(LifestreamAudioPlugin)
        .add_plugins(LanguagePlugin)
        .add_plugins(GamePlugin)
        .add_plugins(FieldPlugin)
        .add_plugins(RandomizerPlugin)
        .add_plugins(WorldPlugin)
        .add_plugins(BikePlugin)
        .add_plugins(ChocoboPlugin)
        .add_plugins(CoasterPlugin)
        .add_plugins(SnowboardPlugin)
        .add_plugins(SubmarinePlugin)
        .add_plugins(CondorPlugin)
        .add_plugins(CreditsPlugin)
        .add_plugins(AttractPlugin)
        .add_plugins(BattlePlugin)
        .add_plugins(BattleVisualsPlugin)
        .add_plugins(StreamApiPlugin)
        .add_plugins(IntegrationPlugin)
        .add_plugins(UiPlugin)
        .add_plugins(GraphicsPlugin)
        .add_plugins(GameMenuPlugin)
        .add_plugins(SavePlugin)
        .add_plugins(MainScreenPlugin)
        .add_systems(OnEnter(AppState::LoadVfs), load_vfs);

    // Startup failures such as missing game data exit with an error status.
    if let AppExit::Error(code) = app.run() {
        process::exit(i32::from(code.get()));
    }
    Ok(())
}

/// Parses `<path>:<slot>` with a slot from 1 through 15 into a path and zero-based slot.
fn parse_native_load(value: &str) -> std::result::Result<(PathBuf, usize), String> {
    let (path, slot) = value
        .rsplit_once(':')
        .ok_or_else(|| format!("native load {value} must read <path>:<slot>"))?;
    let slot = slot
        .parse::<usize>()
        .map_err(|error| format!("invalid native save slot {slot}: {error}"))?;
    if !(1..=15).contains(&slot) {
        return Err(format!("native save slot {slot} is outside 1..=15"));
    }
    Ok((PathBuf::from(path), slot - 1))
}

/// Parses `<width>x<height>` into a positive window size.
fn parse_window_size(value: &str) -> std::result::Result<(u32, u32), String> {
    let (width, height) = value
        .split_once('x')
        .ok_or_else(|| format!("window size {value} must read <width>x<height>"))?;
    let parse = |text: &str| match text.parse::<u32>() {
        Ok(size) if size > 0 => Ok(size),
        Ok(_) => Err(format!("window size {value} must be positive")),
        Err(error) => Err(format!("invalid window size {value}: {error}")),
    };
    Ok((parse(width)?, parse(height)?))
}

/// Parses the minigame and setup of `--minigame`.
fn parse_minigame(value: &str) -> std::result::Result<StartupGame, String> {
    match value {
        "bike" => Ok(StartupGame::Bike(BikeMode::Story)),
        "g-bike" => Ok(StartupGame::Bike(BikeMode::GBike)),
        "chocobo" => Ok(StartupGame::ChocoboRace(ChocoboStartup::Watch)),
        "chocobo-ride" => Ok(StartupGame::ChocoboRace(ChocoboStartup::Ride)),
        "chocobo-long" => Ok(StartupGame::ChocoboRace(ChocoboStartup::WatchLong)),
        "speed-square" => Ok(StartupGame::SpeedSquare),
        "snowboard" => Ok(StartupGame::SnowboardIcicle),
        "snowboard-gs" => Ok(StartupGame::SnowboardGoldSaucer(0)),
        "snowboard-gs-tifa" => Ok(StartupGame::SnowboardGoldSaucer(2)),
        "snowboard-gs-cid" => Ok(StartupGame::SnowboardGoldSaucer(8)),
        "submarine" => Ok(StartupGame::Submarine(0)),
        "submarine-gs" => Ok(StartupGame::Submarine(1)),
        "condor" => Ok(StartupGame::FortCondor {
            battle: 0,
            unlocks: CondorShopUnlocks::default(),
            gil: 3000,
        }),
        "condor-final" => Ok(StartupGame::FortCondor {
            battle: 6,
            unlocks: CondorShopUnlocks {
                fire_catapult: true,
                tristoner: true,
            },
            gil: 10000,
        }),
        _ => Err(format!(
            "unknown minigame {value}; use bike, g-bike, chocobo, chocobo-ride, chocobo-long, speed-square, snowboard, snowboard-gs, snowboard-gs-tifa, snowboard-gs-cid, submarine, submarine-gs, condor or condor-final"
        )),
    }
}

/// Parses a startup disc selector from the command line.
fn parse_startup_disc(value: &str) -> std::result::Result<u8, String> {
    let disc = match value.parse::<u8>() {
        Ok(disc) => disc,
        Err(error) => return Err(format!("invalid disc selector {value}: {error}")),
    };
    if !(1..=3).contains(&disc) {
        return Err(format!("disc selector {disc} is outside 1..=3"));
    }

    Ok(disc)
}

/// Configures process logging for the interactive game executable.
///
/// Returns an error if another logger has already been installed for the
/// process.
fn setup_logger() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Stdout)
        .format_timestamp(Some(env_logger::TimestampPrecision::Millis))
        .filter_module("bevy", log::LevelFilter::Error)
        .filter_module("wgpu", log::LevelFilter::Error)
        .filter_module("naga", log::LevelFilter::Error)
        .filter_module("gilrs", log::LevelFilter::Error)
        .filter_module("calloop", log::LevelFilter::Error)
        .filter_module("symphonia_format_ogg", log::LevelFilter::Error)
        .try_init()?;

    Ok(())
}

/// Requests VFS loading from the configured path.
fn load_vfs(mut messages: MessageWriter<VFSRequestLoad>, config: Res<AppConfig>) {
    messages.write(VFSRequestLoad {
        path: config.vfs_path.clone(),
    });
}
