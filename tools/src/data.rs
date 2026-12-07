//! Selects the game data root that commands read through the VFS.
//!
//! [`DataPath`] is a global option of the `tools` command line. Commands that
//! read game data call [`DataPath::vfs`]; commands that read a file path of
//! their own ignore it.

use anyhow::{Context, Result};
use clap::Args;
use lifestream_vfs::VFS;
use std::path::PathBuf;

/// Game data root option shared by every command.
#[derive(Args)]
pub struct DataPath {
    /// Game installation or data root, such as `./ff7`, for commands that read game data.
    #[arg(short, long, global = true, default_value = "./ff7")]
    pub data_path: PathBuf,
}

impl DataPath {
    /// Opens the VFS rooted at the selected data path.
    pub fn vfs(&self) -> Result<VFS> {
        VFS::from_path(&self.data_path)
            .with_context(|| format!("cannot open game data at {}", self.data_path.display()))
    }
}
