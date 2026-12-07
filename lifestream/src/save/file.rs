//! Autosave file format and filesystem helpers.
//!
//! Files use a fixed binary header followed by a CBOR payload. The header and
//! payload must match the current format version.

use super::publication::write_autosave_file_to_path;

use std::fs::{create_dir_all, File};
use std::io::{Error as IoError, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use lifestream_state::autosave::{AutosaveFile, SAVE_FORMAT_VERSION, SAVE_MAGIC};

/// Writes an autosave file and returns its path.
pub(super) fn write_autosave_file(
    folder: &Path,
    target_name: &str,
    save: &AutosaveFile,
) -> Result<PathBuf> {
    create_dir_all(folder).with_context(|| {
        format!(
            "failed to create autosave folder {}",
            folder.to_string_lossy()
        )
    })?;

    let filename = autosave_filename(target_name);
    let base = folder.join(filename);
    for attempt in 0..1024 {
        let path = if attempt == 0 {
            base.clone()
        } else {
            base.with_extension(format!("{attempt}.las"))
        };
        match write_autosave_file_to_path(&path, save) {
            Ok(()) => return Ok(path),
            Err(error)
                if error
                    .downcast_ref::<IoError>()
                    .is_some_and(|error| error.kind() == ErrorKind::AlreadyExists) =>
            {
                continue
            }
            Err(error) => return Err(error),
        }
    }
    Err(anyhow!(
        "could not reserve an autosave name beside {}",
        base.display()
    ))
}

/// Loads an autosave file from disk.
pub(super) fn load_autosave_file(path: &Path) -> Result<AutosaveFile> {
    let mut file = File::open(path)
        .with_context(|| format!("failed to open autosave file {}", path.display()))?;
    read_autosave_header(&mut file)?;
    ciborium::de::from_reader(file)
        .map_err(|error| anyhow!("failed to decode autosave payload: {}", error))
}

/// Writes the fixed `.las` header to `writer`.
pub(super) fn write_autosave_header<W: Write>(writer: &mut W) -> Result<()> {
    writer
        .write_all(&SAVE_MAGIC)
        .context("failed to write autosave magic")?;
    writer
        .write_all(&SAVE_FORMAT_VERSION.to_le_bytes())
        .context("failed to write autosave format version")?;
    Ok(())
}

/// Reads and validates the fixed `.las` header from `reader`.
fn read_autosave_header<R: Read>(reader: &mut R) -> Result<()> {
    let mut magic = [0u8; SAVE_MAGIC.len()];
    reader
        .read_exact(&mut magic)
        .context("failed to read autosave magic")?;
    if magic != SAVE_MAGIC {
        return Err(anyhow!("autosave magic does not match LIFESTREAM"));
    }

    let mut version_bytes = [0u8; 2];
    reader
        .read_exact(&mut version_bytes)
        .context("failed to read autosave format version")?;
    let version = u16::from_le_bytes(version_bytes);
    if version != SAVE_FORMAT_VERSION {
        return Err(anyhow!(
            "autosave format version {} does not match supported version {}",
            version,
            SAVE_FORMAT_VERSION
        ));
    }

    Ok(())
}

/// Builds the autosave filename for a destination label.
fn autosave_filename(target_name: &str) -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
        .to_string();
    let target = sanitize_target_name(target_name);
    format!("{timestamp}_{target}.las")
}

/// Converts a destination label into a filename-safe component.
fn sanitize_target_name(target_name: &str) -> String {
    let mut sanitized = String::with_capacity(target_name.len());
    for character in target_name.chars() {
        if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
            sanitized.push(character);
        } else {
            sanitized.push('_');
        }
    }

    if sanitized.is_empty() {
        return "field".to_string();
    }

    sanitized
}
