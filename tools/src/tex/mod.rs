//! Groups the texture commands.

mod border;
mod font;
mod info;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Decodes a TEX file with a selected palette and writes a PNG.
    Info(info::Options),
    /// Prints palette-index layouts of the `btl_win` border textures.
    Border(border::Options),
    /// Exports the menu font textures as PNG files and prints their format.
    Font(font::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Info(options) => info::run(options),
            Self::Border(options) => border::run(options, data),
            Self::Font(options) => font::run(options, data),
        }
    }
}
