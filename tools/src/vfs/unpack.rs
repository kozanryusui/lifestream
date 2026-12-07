//! Extracts every VFS file into the current directory tree.
//!
//! Output paths equal the VFS paths, such as `ff7/data/field/md1stin`, so the
//! tree matches the layout that `./debug/vfs_extract` uses.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use std::{fs, path::Path};

/// Options of the VFS extraction.
#[derive(Args)]
pub struct Options {}

/// Writes every VFS file below the current directory.
pub fn run(_options: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    for file in vfs.file_list() {
        let path = Path::new(file.as_str());
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        fs::write(path, vfs.get(file)?)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}
