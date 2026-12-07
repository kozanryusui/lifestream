//! Publishes files through a synced temporary sibling.
//!
//! The writer fills an exclusively created sibling of the destination; the
//! file data is synced before the sibling takes the destination name. A failed
//! write leaves an existing destination unchanged and removes the sibling.
//! Directory metadata durability across power loss is not guaranteed, and
//! concurrent external writers are not coordinated.

use anyhow::{anyhow, Context, Result};
use log::warn;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::Path;
use std::process;

/// Selects how [`publish_file`] places the written file at its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Publication {
    /// Replaces an existing destination.
    Replace,
    /// Creates the destination and fails when it already exists.
    CreateNew,
}

/// Writes a file through `write` and publishes it at `path`.
///
/// `write` receives the temporary sibling; an error from it keeps the
/// destination unchanged. The parent directory must exist.
pub fn publish_file(
    path: &Path,
    publication: Publication,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<()> {
    let mut temporary = None;
    for attempt in 0..1024 {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".tmp.{}.{attempt}", process::id()));
        let candidate = Path::new(&name).to_path_buf();
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temporary = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("failed to create temporary file {}", candidate.display())
                })
            }
        }
    }
    let (temporary_path, mut file) = temporary.ok_or_else(|| {
        anyhow!(
            "could not reserve a temporary file beside {}",
            path.display()
        )
    })?;
    let result = (|| {
        write(&mut file)?;
        file.sync_all()
            .with_context(|| format!("failed to sync {}", temporary_path.display()))?;
        // Closing before publication also permits cleanup on platforms that lock open files.
        drop(file);
        match publication {
            Publication::Replace => fs::rename(&temporary_path, path)
                .with_context(|| format!("failed to replace {}", path.display())),
            Publication::CreateNew => fs::hard_link(&temporary_path, path)
                .with_context(|| format!("failed to publish {}", path.display())),
        }
    })();
    if temporary_path.exists() {
        if let Err(error) = fs::remove_file(&temporary_path) {
            warn!(
                "Failed to remove temporary file {}: {error}",
                temporary_path.display()
            );
        }
    }
    result
}
