//! Resolves supported installation layouts to a physical data directory.
//!
//! The VFS and tools that edit archive files use the same layout rules.
//! [`default_install_roots`] lists the default Steam installations that
//! callers probe when no path is given.

use anyhow::{bail, ensure, Context, Result};
use log::info;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Installation folder names below `steamapps/common`, in probe order.
///
/// The 2013 release comes first because it is the primary data target.
const STEAM_GAME_FOLDERS: [&str; 2] = ["FINAL FANTASY VII", "FINAL FANTASY VII Steam Edition"];

/// Returns the default Steam installation folders of the game that exist on this machine.
///
/// The list covers the default Steam library of the platform, including the
/// Flatpak Steam on Linux. Libraries on other drives are not probed; callers
/// pass their path explicitly.
pub fn default_install_roots() -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    if cfg!(windows) {
        libraries.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    } else if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        libraries.push(home.join(".local/share/Steam"));
        libraries.push(home.join(".steam/steam"));
        libraries.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    STEAM_GAME_FOLDERS
        .iter()
        .flat_map(|folder| {
            libraries
                .iter()
                .map(move |library| library.join("steamapps/common").join(folder))
        })
        .filter(|path| path.is_dir())
        .collect()
}

/// Resolves a data directory, an installation containing `data`, or a tree containing `ff7/data`.
///
/// The Steam release with Japanese keeps its data in `ff7/workingdir/data` of
/// the installation, so `workingdir/data` and `ff7/workingdir/data` also resolve.
///
/// If both nested layouts exist, resolution fails rather than guessing. Callers
/// with an explicit data directory can use [`crate::VFS::from_data_path`] to bypass
/// layout detection. Returned paths are canonical filesystem paths.
pub fn resolve_data_root(path: impl AsRef<Path>) -> Result<PathBuf> {
    let path = path.as_ref();
    let root = path
        .canonicalize()
        .with_context(|| format!("failed to resolve game root {}", path.display()))?;
    ensure!(
        root.is_dir(),
        "game root is not a directory: {}",
        root.display()
    );
    let mut nested = None;
    for candidate in [
        root.join("data"),
        root.join("ff7/data"),
        root.join("workingdir/data"),
        root.join("ff7/workingdir/data"),
    ] {
        match fs::metadata(&candidate) {
            Ok(metadata) if metadata.is_dir() => {
                if nested.is_some() {
                    bail!("ambiguous game root {} contains both data and ff7/data; supply the data directory", root.display());
                }
                nested = Some(candidate);
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("failed to inspect data root {}", candidate.display())
                })
            }
        }
    }
    let data = nested.unwrap_or(root);
    let data = data
        .canonicalize()
        .with_context(|| format!("failed to resolve data directory {}", data.display()))?;
    info!("Resolved game data root: {}", data.display());
    Ok(data)
}
