//! Command-line startup resources.
//!
//! The executable inserts these resources from CLI arguments. Save
//! systems read them to decide where autosaves are written, whether startup
//! should load an existing `.las` file, and whether startup should enter a
//! named field without showing the main screen. Field VM startup also consumes
//! memory overrides stored here.

use std::path::PathBuf;

use bevy::prelude::*;

/// Command-line autosave output directory.
///
/// Inserted by the executable when `--autosave <folder>` is present. Save
/// writing systems create this folder before writing `.las` files.
#[derive(Resource, Debug, Clone)]
pub struct AutosaveFolder {
    /// Filesystem path that receives `.las` autosave files.
    pub folder: PathBuf,
}

/// Command-line startup save path.
///
/// Inserted by the executable when `--load-save <path>` is present. The
/// startup load system consumes the file after VFS and UI resources are ready.
#[derive(Resource, Debug, Clone)]
pub struct LoadSavePath {
    /// Filesystem path to the `.las` file loaded during startup.
    pub path: PathBuf,
}

/// Command-line startup request for a native save slot.
///
/// Inserted by the executable when `--load-native <path>:<slot>` is present.
/// The save module loads it like a confirmed Continue once the application
/// runs, and the title screen stays unloaded.
#[derive(Resource, Debug, Clone)]
pub struct StartupNativeLoad {
    /// Filesystem path to the `saveNN.ff7` container.
    pub path: PathBuf,
    /// Zero-based slot within the container.
    pub slot: usize,
}

/// Command-line startup field request.
///
/// Inserted by the executable when `--field <FIELD>` is present. Startup
/// loading enters the named field after VFS and UI resources are ready. When
/// combined with [`LoadSavePath`], the save loader applies the save memory
/// snapshot but ignores the saved spawn target.
#[derive(Resource, Debug, Clone)]
pub struct StartupFieldLoad {
    /// Field archive name under `ff7/data/field`.
    pub field_name: String,
    /// Requested walkmesh triangle id in the target field, or triangle `0`.
    pub walkmesh: Option<u16>,
}
