//! Bevy integration for the virtual file system.
//!
//! This module owns the [`VFS`] resource used by loaders to access game data.
//! Startup requests create the VFS and advance [`crate::state::AppState`] to
//! required resource loading.
//!
//! A request without a path tries the installation of the last successful
//! start, then the default Steam installations. When no candidate loads, the
//! loader logs each candidate with its error and exits the application with an
//! error status, because nothing can run without game data.

use crate::preferences::Preferences;
use crate::state::AppState;
use lifestream_localization::Localization;

use lifestream_formats::Parsable;
use lifestream_vfs::{self, VFSPath};
use log::{error, info};

use anyhow::Result;
use bevy::{
    ecs::{message::MessageReader, schedule::common_conditions::on_message},
    prelude::*,
};
use std::path::PathBuf;
use std::sync::Arc;

/// Resource that provides access to the virtual file system.
#[derive(Resource, Clone)]
pub struct VFS {
    /// Archive access shared by scene loaders and background asset tasks.
    pub vfs: Arc<lifestream_vfs::VFS>,
}

impl VFS {
    /// Retrieves raw file bytes from the VFS.
    pub fn get(&self, filename: &str) -> Result<Vec<u8>> {
        let path = VFSPath::from(filename);

        match self.vfs.get(&path) {
            Ok(bytes) => Ok(bytes),
            Err(e) => {
                error!("Could not load file {}: {}", filename, e);
                Err(e)
            }
        }
    }

    /// Retrieves and parses file data from the VFS using streaming readers.
    pub fn get_parsed<T: Parsable>(&self, filename: &str) -> Result<T> {
        match self.vfs.get_parsed(filename) {
            Ok(f) => Ok(f),
            Err(e) => {
                error!("Could not load file {}: {}", filename, e);
                Err(e)
            }
        }
    }

    /// Checks if a file exists in the VFS.
    pub fn file_exists(&self, filename: &str) -> bool {
        self.vfs.file_exists(VFSPath::from(filename))
    }
}

/// Requests loading the VFS once during startup.
#[derive(Message)]
pub struct VFSRequestLoad {
    /// Game installation or data root; `None` probes the stored and default installations.
    pub path: Option<PathBuf>,
}

/// Plugin that integrates the VFS functionality with Bevy.
pub struct VFSPlugin;

impl Plugin for VFSPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<VFSRequestLoad>().add_systems(
            Update,
            vfs_load_request_listener.run_if(on_message::<VFSRequestLoad>),
        );
    }
}

/// Loads the VFS from the first candidate installation that indexes and advances to resource loading.
///
/// Stores the loaded installation in [`Preferences::game_path`]. Writes
/// [`AppExit`] with an error status when every candidate fails.
fn vfs_load_request_listener(
    mut commands: Commands,
    mut next_state: ResMut<NextState<AppState>>,
    mut requests: MessageReader<VFSRequestLoad>,
    mut preferences: ResMut<Preferences>,
    mut exits: MessageWriter<AppExit>,
) {
    let Some(request) = requests.read().last() else {
        return;
    };
    let candidates: Vec<PathBuf> = match &request.path {
        Some(path) => vec![path.clone()],
        None => preferences
            .game_path
            .iter()
            .cloned()
            .chain(lifestream_vfs::default_install_roots())
            .collect(),
    };
    let mut failures = Vec::new();
    for candidate in candidates {
        match lifestream_vfs::VFS::localized(
            &candidate,
            &lifestream_vfs::STEAM,
            preferences.language,
        ) {
            Ok(vfs) => {
                info!("Loaded game data from {}", candidate.display());
                // An absolute path stays valid when a later start runs from another directory.
                let stored = candidate.canonicalize().unwrap_or(candidate);
                if preferences.game_path.as_ref() != Some(&stored) {
                    preferences.game_path = Some(stored);
                }
                commands.insert_resource(Localization::new(&vfs.language));
                commands.insert_resource(VFS { vfs: Arc::new(vfs) });
                next_state.set(AppState::LoadRequiredResources);
                return;
            }
            Err(error) => failures.push(format!("{}: {error:#}", candidate.display())),
        }
    }
    if failures.is_empty() {
        error!("No game installation found. Pass the FINAL FANTASY VII installation folder as the first argument.");
    } else {
        error!(
            "Cannot load the game data. Pass the FINAL FANTASY VII installation folder as the first argument.\n{}",
            failures.join("\n")
        );
    }
    exits.write(AppExit::error());
}
