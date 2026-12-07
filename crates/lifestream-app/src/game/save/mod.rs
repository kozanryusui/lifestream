//! Native save discovery and container reads belong to the engine filesystem owner.
//!
//! Browsers retain decoded containers for consistent preview and confirmation.
//! Discovery never creates files or directories.
//!
//! Each container `saveNN.ff7` can have a side file `saveNN.lifestream` that
//! holds the [`SaveExtensionFile`] of its slots. A missing side file has no
//! entries.

use crate::user_dirs;

use anyhow::{ensure, Context, Result};
use bevy::prelude::Resource;
use lifestream_formats::{Parsable, PcSave};
use lifestream_state::SaveExtensionFile;
use log::warn;
use std::{
    fs::{self, File},
    io::{BufReader, ErrorKind},
    path::{Path, PathBuf},
};

/// File extension of the side file next to a native container.
const EXTENSION_FILE_EXTENSION: &str = "lifestream";

/// Selects the native save directory for browsing and publication.
#[derive(Resource, Debug, Clone)]
pub struct NativeSaveDirectory {
    /// Host filesystem directory containing `save00.ff7` through `save09.ff7`.
    pub path: PathBuf,
}

impl Default for NativeSaveDirectory {
    /// Uses `saves` in the user data directory, or `./saves` when the environment names none.
    fn default() -> Self {
        Self {
            path: user_dirs::data_dir().map_or_else(
                || PathBuf::from("saves"),
                |directory| directory.join("saves"),
            ),
        }
    }
}

/// Describes file discovery without interpreting native slot data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeFileStatus {
    /// An existing file can be opened for reading.
    Readable,
    /// No file exists at this position; Save may create it after confirmation.
    Missing,
    /// A filesystem error prevents opening this position.
    Unavailable,
}

/// Identifies a file-grid position in the zero-based range `0..10`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSaveFile {
    /// Zero-based filename suffix in `0..10`, selected when the browser constructs the identity.
    pub(super) index: u8,
}

impl NativeSaveFile {
    /// Creates a file identity from a zero-based native container index in `0..10`.
    pub fn new(index: u8) -> Result<Self> {
        ensure!(
            index < 10,
            "native save file index {index} is outside 0..10"
        );
        Ok(Self { index })
    }
}

impl NativeSaveDirectory {
    /// Probes readability of all ten files without decoding containers or slots.
    pub fn availability(&self) -> [NativeFileStatus; 10] {
        std::array::from_fn(|index| {
            let path = self.path.join(format!("save{index:02}.ff7"));
            match File::open(&path) {
                Ok(_) => NativeFileStatus::Readable,
                Err(error) => {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        warn!("Cannot open native save {}: {error}", path.display());
                    }
                    if error.kind() == ErrorKind::NotFound {
                        NativeFileStatus::Missing
                    } else {
                        NativeFileStatus::Unavailable
                    }
                }
            }
        })
    }

    /// Reads a selected container while preserving file context on failure.
    pub fn read(&self, file: &NativeSaveFile) -> Result<PcSave> {
        let path = self.path.join(format!("save{:02}.ff7", file.index));
        let file = File::open(&path).with_context(|| format!("open {}", path.display()))?;
        PcSave::from_reader(&mut BufReader::new(file))
            .with_context(|| format!("decode {}", path.display()))
    }

    /// Reads an existing container or identifies a missing file eligible for creation.
    /// Permission and format errors never become empty containers.
    pub fn read_for_save(&self, file: &NativeSaveFile) -> Result<Option<PcSave>> {
        let path = self.path.join(format!("save{:02}.ff7", file.index));
        match File::open(&path) {
            Ok(file) => PcSave::from_reader(&mut BufReader::new(file))
                .map(Some)
                .with_context(|| format!("decode {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("open {}", path.display())),
        }
    }

    /// Returns the path of a container's side file.
    pub fn extension_path(&self, file: &NativeSaveFile) -> PathBuf {
        self.path
            .join(format!("save{:02}.{EXTENSION_FILE_EXTENSION}", file.index))
    }

    /// Reads the side file of a selected container.
    pub fn read_extension(&self, file: &NativeSaveFile) -> Result<SaveExtensionFile> {
        read_extension_file(&self.extension_path(file))
    }
}

/// Reads the side file of the container at `container`.
///
/// The side file has the container's name with the `lifestream` extension. A
/// missing side file returns a file without entries.
pub fn read_extension_for(container: &Path) -> Result<SaveExtensionFile> {
    read_extension_file(&container.with_extension(EXTENSION_FILE_EXTENSION))
}

/// Reads a side file, or returns a file without entries when it does not exist.
fn read_extension_file(path: &Path) -> Result<SaveExtensionFile> {
    match fs::read(path) {
        Ok(bytes) => SaveExtensionFile::from_json(&bytes)
            .with_context(|| format!("decode {}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(SaveExtensionFile::default()),
        Err(error) => Err(error).with_context(|| format!("open {}", path.display())),
    }
}

mod language_text;
pub use language_text::{encode_text, localize_loaded_save};
mod publication;
pub use publication::{publish, publish_extension};

mod request;
pub use request::{
    LoadedDestination, NativeLoadOutcome, NativeLoadRequest, NativeWriteOutcome, NativeWriteRequest,
};
