//! Runs the inspection, generation and test commands of the project.
//!
//! The command line has the shape `tools [--data-path <root>] <group> <command>`.
//! Each group module owns its subcommands; [`DataPath`] opens the VFS for the
//! commands that read game data.
//!
//! Log output goes to stdout and follows `RUST_LOG`.
//!
//! # Groups
//!
//! | Group | Scope |
//! |---|---|
//! | `vfs` | VFS extraction and parser compatibility scans |
//! | `tex` | Texture decoding and font and border texture checks |
//! | `field` | Field data, background tiles, music references and dialog text |
//! | `field-vm` | Field script parsing, opcode statistics and the interactive VM |
//! | `world-vm` | World program compilation and the interactive VM |
//! | `battle` | Scene attacks, enemy packages, actor streams, motions and battle text |
//! | `battle-vm` | Battle AI compilation and the interactive VM |
//! | `save` | Native PC save inspection and editing |
//! | `sound` | Sound effect extraction |
//! | `minigame` | Minigame course tables and archive checks |
//! | `credits` | Ending credits lines and credits archive checks |
//! | `gen` | Rust tables and JSON resources generated from the game executable |
//! | `randomizer` | Reward sites, autosave timelines, field connections and script differences between data sets for the randomizer |
//! | `api` | Description files of the stream API |
//! | `smoke` | Game and battle inspector smoke test |

mod api;
mod battle;
mod battle_vm;
mod credits;
mod data;
mod field;
mod field_vm;
mod generate;
mod minigame;
mod randomizer;
mod save;
mod smoke;
mod sound;
mod tex;
mod vfs;
mod world_vm;

use data::DataPath;

use anyhow::Result;
use clap::{Parser, Subcommand};
use env_logger::{Builder, Target};

/// Command line of the `tools` binary.
#[derive(Parser)]
#[command(about = "Inspection, generation and test commands for Lifestream")]
struct Cli {
    /// Game data root for commands that read through the VFS.
    #[command(flatten)]
    data: DataPath,
    /// Selected command group.
    #[command(subcommand)]
    group: Group,
}

/// Command groups.
#[derive(Subcommand)]
enum Group {
    /// VFS extraction and parser compatibility scans.
    #[command(subcommand)]
    Vfs(vfs::Command),
    /// Texture decoding and font and border texture checks.
    #[command(subcommand)]
    Tex(tex::Command),
    /// Field data, background tiles, music references and dialog text.
    #[command(subcommand)]
    Field(field::Command),
    /// Field script parsing, opcode statistics and the interactive field VM.
    #[command(subcommand)]
    FieldVm(field_vm::Command),
    /// World program compilation and the interactive world VM.
    #[command(subcommand)]
    WorldVm(world_vm::Command),
    /// Scene attacks, enemy packages, actor streams, motions and battle text.
    #[command(subcommand)]
    Battle(battle::Command),
    /// Battle AI compilation and the interactive battle VM.
    #[command(subcommand)]
    BattleVm(battle_vm::Command),
    /// Native PC save inspection and editing.
    #[command(subcommand)]
    Save(save::Command),
    /// Sound effect extraction.
    #[command(subcommand)]
    Sound(sound::Command),
    /// Minigame course tables and archive checks.
    #[command(subcommand)]
    Minigame(minigame::Command),
    /// Prints the ending credits lines and parses the credits archive textures.
    Credits(credits::Options),
    /// Rust tables and JSON resources generated from the game executable.
    #[command(subcommand, name = "gen")]
    Generate(generate::Command),
    /// Reward sites, autosave timelines, field connections and script differences between data sets for the randomizer.
    #[command(subcommand)]
    Randomizer(randomizer::Command),
    /// Description files of the stream API.
    #[command(subcommand)]
    Api(api::Command),
    /// Builds the game and checks field and world startup; fails on panics, error logs and faults.
    Smoke(smoke::Options),
}

/// Parses the command line and runs the selected command.
fn main() -> Result<()> {
    Builder::new()
        .parse_default_env()
        .target(Target::Stdout)
        .init();
    let cli = Cli::parse();
    match cli.group {
        Group::Vfs(command) => command.run(&cli.data),
        Group::Tex(command) => command.run(&cli.data),
        Group::Field(command) => command.run(&cli.data),
        Group::FieldVm(command) => command.run(&cli.data),
        Group::WorldVm(command) => command.run(&cli.data),
        Group::Battle(command) => command.run(&cli.data),
        Group::BattleVm(command) => command.run(&cli.data),
        Group::Save(command) => command.run(),
        Group::Sound(command) => command.run(&cli.data),
        Group::Minigame(command) => command.run(&cli.data),
        Group::Credits(options) => credits::run(options, &cli.data),
        Group::Generate(command) => command.run(),
        Group::Randomizer(command) => command.run(&cli.data),
        Group::Api(command) => command.run(),
        Group::Smoke(options) => smoke::run(options, &cli.data),
    }
}
