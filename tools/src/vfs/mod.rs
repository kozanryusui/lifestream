//! Groups the commands that read the VFS as a whole.

mod check;
mod unpack;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Extracts every VFS file into the current directory tree.
    Unpack(unpack::Options),
    /// Parses selected game formats through the VFS and reports failures; fails when a parser fails.
    Check(check::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Unpack(options) => unpack::run(options, data),
            Self::Check(options) => check::run(options, data),
        }
    }
}
