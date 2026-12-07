//! Groups the native PC save and Lifestream autosave commands.

mod edit;
mod info;
mod max;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Prints party, progression, placement, inventory and configuration statistics of PC save slots.
    Info(info::Options),
    /// Sets HP and MP of every character in a PC save slot in place.
    Edit(edit::Options),
    /// Raises every character of a Lifestream autosave (`.las`) to level 99, maximum stats, HP and MP in place.
    Max(max::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self) -> Result<()> {
        match self {
            Self::Info(options) => info::run(options),
            Self::Edit(options) => edit::run(options),
            Self::Max(options) => max::run(options),
        }
    }
}
