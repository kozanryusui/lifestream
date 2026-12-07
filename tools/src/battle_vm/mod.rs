//! Groups the battle AI script commands.

mod inspect;
mod run;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Compiles party and scene AI arenas and prints summaries, listings or text.
    Inspect(inspect::Options),
    /// Runs battle AI scripts against a deterministic console host and prints side effects.
    Run(run::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Inspect(options) => inspect::run(options, data),
            Self::Run(options) => run::run(options, data),
        }
    }
}
