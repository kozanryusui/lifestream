//! Native containers and their side files publish through a synced temporary
//! sibling before replacement.
//!
//! Failed writes preserve existing data. New files publish without replacing a
//! destination that appeared after browsing; existing files are checked again
//! before replacement. This does not coordinate concurrent external writers.

use super::{NativeSaveDirectory, NativeSaveFile};

use crate::publication::{publish_file, Publication};

use anyhow::{ensure, Context, Result};
use lifestream_formats::PcSave;
use lifestream_state::SaveExtensionFile;
use std::{fs, io::Write};

/// Publishes encoded bytes and retains the old destination on preparation failure.
///
/// `bytes` contains an encoded native container. An existing `source` must match
/// the current file before replacement. Absence creates a file only while the
/// selected destination remains missing.
pub fn publish(
    directory: &NativeSaveDirectory,
    file: &NativeSaveFile,
    source: Option<&PcSave>,
    bytes: &[u8],
) -> Result<()> {
    fs::create_dir_all(&directory.path).context("create native save directory")?;
    let path = directory.path.join(format!("save{:02}.ff7", file.index));
    let publication = if source.is_some() {
        Publication::Replace
    } else {
        Publication::CreateNew
    };
    publish_file(&path, publication, |output| {
        output.write_all(bytes).context("write native save")?;
        if let Some(source) = source {
            ensure!(
                directory.read(file)? == *source,
                "native save changed while browsing; reopen the file"
            );
        }
        Ok(())
    })
}

/// Publishes the side file of a container after its container was published.
///
/// Replaces an existing side file or creates a missing one. A missing side
/// file stays missing while the container has no entries, so a normal game
/// needs only its container. The parent directory exists because [`publish`]
/// created it.
pub fn publish_extension(
    directory: &NativeSaveDirectory,
    file: &NativeSaveFile,
    extension: &SaveExtensionFile,
) -> Result<()> {
    let path = directory.extension_path(file);
    let exists = path.exists();
    if !exists && extension.is_empty() {
        return Ok(());
    }
    let bytes = extension.to_json()?;
    let publication = if exists {
        Publication::Replace
    } else {
        Publication::CreateNew
    };
    publish_file(&path, publication, |output| {
        output.write_all(&bytes).context("write save extension")
    })
}
