//! Groups the sound commands.

mod extract;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Extracts the sound effects of `audio.fmt` and `audio.dat` into WAV files.
    Extract(extract::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Extract(options) => extract::run(options, data),
        }
    }
}
