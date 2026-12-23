//! Installs the development tools from their command-line options.
//!
//! The `dev-tools` feature builds this module. It owns the options for the
//! battle viewer, the field debug overlays, the field script and scene traces,
//! scripted input, screenshots, the timed exit, the control channel, frame statistics and
//! development field patches. The
//! release build leaves these options and their plugins out.

use crate::{
    automation::{parse_script, Automation, AutomationPlugin},
    control::{ControlChannel, ControlPlugin},
    field_patch,
    frame_stats::{FrameStats, FrameStatsPlugin},
    scene_trace::{SceneTrace, SceneTracePlugin},
};
use lifestream_app::game::GameRandom;
use lifestream_app::scene::FieldSpawn;
use lifestream_battle::{BattleHandoffPreview, BattleViewer};
use lifestream_field::{debug::FieldDebugPlugin, vm::VmTrace};
use lifestream_randomizer::{
    ArchipelagoGoalTest, ArchipelagoLogin, ArchipelagoLoginText, RandomizerBattleTestItems,
    RandomizerOptionOverrides, RandomizerSeedText, RandomizerStartOverride, RandomizerTestItems,
};
use lifestream_randomizer_logic::preset::OptionPreset;
use lifestream_randomizer_logic::rule::OptionValue;

use anyhow::{anyhow, Result};
use bevy::prelude::*;
use clap::Args;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::path::PathBuf;

/// Command-line options of the development tools.
#[derive(Args, Debug)]
pub struct DevArgs {
    /// Exercises battle source suspension for the requested number of 30 Hz ticks.
    #[arg(long, value_name = "TICKS", requires = "field", value_parser = clap::value_parser!(u32).range(1..))]
    battle_handoff_ticks: Option<u32>,
    /// Displays the selected formation's stage after startup field loading.
    #[arg(long, value_name = "FORMATION", requires = "field")]
    battle_viewer: Option<u16>,
    /// Displays a split actor model at the battle origin for motion inspection.
    #[arg(long, requires = "battle_viewer", conflicts_with = "battle_actors")]
    battle_model: Option<u16>,
    /// Selects the development model's weapon mesh index, from zero through fifteen.
    #[arg(long, requires = "battle_model", value_parser = clap::value_parser!(u8).range(0..=15))]
    battle_weapon: Option<u8>,
    /// Displays occupied enemy formation slots in the development viewer.
    #[arg(long, requires = "battle_viewer")]
    battle_actors: bool,
    /// Adds the persistent active party to the development battle formation.
    #[arg(long, requires = "battle_actors")]
    battle_party: bool,
    /// Selects a base motion slot for development actor playback.
    #[arg(long, default_value_t = 0, requires = "battle_viewer")]
    battle_motion: u16,
    /// Seeds gameplay random draws in the development battle viewer.
    #[arg(long, default_value_t = 1, requires = "battle_viewer")]
    battle_seed: u64,
    /// Adds the field debug overlays, debug menus and camera offset input.
    #[arg(long)]
    debug: bool,
    /// Writes a field script position trace to this file.
    #[arg(long, value_name = "PATH")]
    vm_trace: Option<PathBuf>,
    /// Writes the scene stack and the camera states of every changed frame to this file.
    #[arg(long, value_name = "PATH")]
    scene_trace: Option<PathBuf>,
    /// Input script with `<tick> <press|hold|release> <button>` lines; ticks count 30 Hz updates.
    #[arg(long, value_name = "PATH")]
    input_script: Option<PathBuf>,
    /// Saves a window screenshot at a tick, as `<tick>:<path>`; repeatable.
    #[arg(long, value_name = "TICK:PATH", value_parser = parse_screenshot)]
    screenshot: Vec<(u32, PathBuf)>,
    /// Opens the line-based control channel on `127.0.0.1:<PORT>` for input,
    /// waits, screenshots and state queries while the game runs.
    #[arg(long, value_name = "PORT")]
    control: Option<u16>,
    /// Exits the application after the given number of 30 Hz updates.
    #[arg(long, value_name = "TICK")]
    exit_after: Option<u32>,
    /// Records frame times and their phases from the given 30 Hz update and
    /// logs their statistics on exit; use with `--exit-after` and `--no-vsync`.
    #[arg(long, value_name = "TICK", requires = "exit_after")]
    frame_stats: Option<u32>,
    /// Applies a field patch file whenever its field loads; repeatable.
    #[arg(long, value_name = "FILE")]
    field_patch: Vec<PathBuf>,
    /// Starts randomizer games at `<field>:<x>:<y>:<triangle>` instead of the start location.
    #[arg(long, value_name = "FIELD:X:Y:TRIANGLE", value_parser = parse_randomizer_start)]
    randomizer_start: Option<RandomizerStartOverride>,
    /// Fills the seed row of the randomizer options window, so that scene
    /// tests generate the same placement on every run.
    #[arg(long, value_name = "TEXT")]
    randomizer_seed: Option<String>,
    /// Sets an option of the randomizer options window as `KEY=VALUE`, a
    /// number or a choice value; repeatable.
    #[arg(long, value_name = "KEY=VALUE")]
    randomizer_option: Vec<String>,
    /// Fills the Archipelago connection window with `<server>/<slot>` or
    /// `<server>/<slot>/<password>`, so that scene tests connect without typing.
    #[arg(long, value_name = "SERVER/SLOT[/PASSWORD]", value_parser = parse_archipelago_login)]
    archipelago_login: Option<ArchipelagoLogin>,
    /// Reports the goal of the Archipelago game once a session exists.
    #[arg(long)]
    archipelago_goal: bool,
    /// Sends a randomizer item, by its definition key, from outside the game
    /// once a randomizer game runs; repeatable.
    #[arg(long, value_name = "KEY")]
    randomizer_receive: Vec<String>,
    /// Sends a randomizer item, by its definition key, from outside the game
    /// once the first battle runs; repeatable.
    #[arg(long, value_name = "KEY")]
    randomizer_receive_in_battle: Vec<String>,
    /// Seeds the game's random generator instead of the operating system, so
    /// that runs with the same input script repeat, battles included.
    #[arg(long, value_name = "SEED")]
    random_seed: Option<u64>,
}

/// Inserts the requested tool resources and adds the tool plugins.
///
/// Call it before the scene plugins are added. Returns an error when a trace
/// file cannot be created, the input script cannot be read or the control
/// port cannot be bound.
pub fn install(app: &mut App, args: DevArgs) -> Result<()> {
    if let Some(formation) = args.battle_viewer {
        app.insert_resource(BattleViewer {
            formation,
            ticks: args.battle_handoff_ticks,
            model: args.battle_model,
            weapon: args.battle_weapon,
            actors: args.battle_actors,
            party: args.battle_party,
            motion: args.battle_motion,
            seed: args.battle_seed,
        });
    } else if let Some(ticks) = args.battle_handoff_ticks {
        app.insert_resource(BattleHandoffPreview { ticks });
    }
    if let Some(path) = &args.vm_trace {
        app.insert_resource(VmTrace::create(path)?);
    }
    if let Some(path) = &args.scene_trace {
        app.insert_resource(SceneTrace::create(path)?);
    }
    app.add_plugins(SceneTracePlugin);
    let mut screenshots = args.screenshot;
    screenshots.sort_by_key(|(tick, _)| *tick);
    app.insert_resource(Automation {
        steps: match &args.input_script {
            Some(path) => parse_script(path)?,
            None => Vec::new(),
        },
        screenshots,
        exit_after: args.exit_after,
    })
    .add_plugins(AutomationPlugin);
    if let Some(port) = args.control {
        app.insert_resource(ControlChannel::bind(port)?)
            .add_plugins(ControlPlugin);
    }
    if let Some(from) = args.frame_stats {
        app.insert_resource(FrameStats::new(from));
    }
    app.add_plugins(FrameStatsPlugin);

    if args.debug {
        app.add_plugins(FieldDebugPlugin);
    }
    if !args.field_patch.is_empty() {
        field_patch::install(app, &args.field_patch)?;
    }
    if let Some(start) = args.randomizer_start {
        app.insert_resource(start);
    }
    if let Some(seed) = args.randomizer_seed {
        app.insert_resource(RandomizerSeedText(seed));
    }
    if !args.randomizer_option.is_empty() {
        let mut preset = OptionPreset::default();
        for text in &args.randomizer_option {
            let (key, value) = text
                .split_once('=')
                .ok_or_else(|| anyhow!("randomizer option {text} must read KEY=VALUE"))?;
            let value = value.parse::<i64>().map_or_else(
                |_| OptionValue::Text(value.to_string()),
                OptionValue::Integer,
            );
            preset.options.insert(key.to_string(), value);
        }
        app.insert_resource(RandomizerOptionOverrides(preset));
    }
    if let Some(login) = args.archipelago_login {
        app.insert_resource(ArchipelagoLoginText(login));
    }
    if args.archipelago_goal {
        app.insert_resource(ArchipelagoGoalTest);
    }
    if let Some(seed) = args.random_seed {
        app.insert_resource(GameRandom {
            rng: SmallRng::seed_from_u64(seed),
        });
    }
    if !args.randomizer_receive.is_empty() {
        app.insert_resource(RandomizerTestItems(args.randomizer_receive));
    }
    if !args.randomizer_receive_in_battle.is_empty() {
        app.insert_resource(RandomizerBattleTestItems(args.randomizer_receive_in_battle));
    }
    Ok(())
}

/// Parses `<server>/<slot>` or `<server>/<slot>/<password>` into an Archipelago login.
fn parse_archipelago_login(value: &str) -> std::result::Result<ArchipelagoLogin, String> {
    let mut parts = value.splitn(3, '/');
    let (Some(server), Some(slot)) = (parts.next(), parts.next()) else {
        return Err(format!(
            "Archipelago login {value} must read <server>/<slot>[/<password>]"
        ));
    };
    Ok(ArchipelagoLogin {
        server: server.to_string(),
        slot: slot.to_string(),
        password: parts.next().unwrap_or_default().to_string(),
    })
}

/// Parses `<field>:<x>:<y>:<triangle>` into a randomizer start position.
fn parse_randomizer_start(value: &str) -> std::result::Result<RandomizerStartOverride, String> {
    let parts: Vec<&str> = value.split(':').collect();
    let [field, x, y, triangle] = parts.as_slice() else {
        return Err(format!(
            "randomizer start {value} must read <field>:<x>:<y>:<triangle>"
        ));
    };
    let number = |text: &str| {
        text.parse::<i16>()
            .map_err(|error| format!("invalid number {text}: {error}"))
    };
    Ok(RandomizerStartOverride {
        field: field.to_string(),
        spawn: FieldSpawn {
            x: number(x)?,
            y: number(y)?,
            walkmesh: triangle
                .parse::<u16>()
                .map_err(|error| format!("invalid triangle {triangle}: {error}"))?,
            direction: 0,
        },
    })
}

/// Parses `<tick>:<path>` into a screenshot request.
fn parse_screenshot(value: &str) -> std::result::Result<(u32, PathBuf), String> {
    let (tick, path) = value
        .split_once(':')
        .ok_or_else(|| format!("screenshot {value} must read <tick>:<path>"))?;
    let tick = tick
        .parse::<u32>()
        .map_err(|error| format!("invalid screenshot tick {tick}: {error}"))?;
    Ok((tick, PathBuf::from(path)))
}
