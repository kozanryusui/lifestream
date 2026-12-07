//! Groups the battle data commands.

mod actor_opcodes;
mod attacks;
mod enemy;
mod enemy_stats;
mod formation;
mod motion;
mod text;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Lists scene attack records with names, effect ids, calculations, additional effects and targeting.
    Attacks(attacks::Options),
    /// Inspects the battle model package of an enemy or of the enemies of a formation.
    Enemy(enemy::Options),
    /// Prints the level and stats of every enemy as a tab-separated table.
    EnemyStats(enemy_stats::Options),
    /// Prints the battle configuration, cameras and enemy slots of formations.
    Formation(formation::Options),
    /// Prints a markdown table of actor `.B` stream opcodes with site counts and enemies.
    ActorOpcodes(actor_opcodes::Options),
    /// Lists motion-bank headers and decodes the poses of a selected slot.
    Motion(motion::Options),
    /// Prints decoded kernel2 battle text entries with control and substitution codes.
    Text(text::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Attacks(options) => attacks::run(options, data),
            Self::Enemy(options) => enemy::run(options, data),
            Self::EnemyStats(options) => enemy_stats::run(options, data),
            Self::Formation(options) => formation::run(options, data),
            Self::ActorOpcodes(options) => actor_opcodes::run(options, data),
            Self::Motion(options) => motion::run(options, data),
            Self::Text(options) => text::run(options, data),
        }
    }
}
