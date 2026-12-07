//! Groups the world script commands.

mod inspect;
mod run;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Compiles the world programs and prints summaries or listings.
    Inspect(inspect::Options),
    /// Steps world scripts interactively against a console host.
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
