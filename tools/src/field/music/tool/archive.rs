//! Rebuilds and validates `flevel.lgp` for the `field_music` binary.
//!
//! The temporary archive is parsed before installation. Every untouched member
//! must retain identical payload bytes, and the replacement field must expose
//! the requested AKAO identifier through both editable and semantic parsers.

use anyhow::{bail, Context, Result};
use lifestream_formats::fld::{AkaoEntry, EditableField};
use lifestream_formats::{Parsable, FLD, LGP};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::Path;

/// Writes and validates a rebuilt archive at a temporary sibling path.
pub(super) fn write_rebuilt_archive(
    original: &LGP,
    field_name: &str,
    temp_path: &Path,
    akao_index: usize,
    song_id: u16,
) -> Result<()> {
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp_path)
        .with_context(|| format!("failed to create temporary archive {}", temp_path.display()))?;

    let write_result = (|| {
        original.write(&mut output)?;
        output.sync_all()?;
        Ok(())
    })();
    drop(output);
    if let Err(error) = write_result {
        remove_failed_temp(temp_path);
        return Err(error);
    }

    let validation = validate_archive(original, field_name, temp_path, akao_index, song_id);
    if validation.is_err() {
        remove_failed_temp(temp_path);
    }
    validation
}

/// Verifies paths, payloads, and the requested semantic AKAO change.
fn validate_archive(
    original: &LGP,
    field_name: &str,
    temp_path: &Path,
    akao_index: usize,
    song_id: u16,
) -> Result<()> {
    let rebuilt = LGP::from_path(temp_path)?;
    let original_names: BTreeSet<&str> = original.file_list().collect();
    let rebuilt_names: BTreeSet<&str> = rebuilt.file_list().collect();
    if original_names != rebuilt_names {
        bail!("rebuilt LGP member paths do not match the source archive");
    }

    for name in original_names {
        let expected = original.get(name)?;
        if rebuilt.get(name)? != expected {
            bail!("rebuilt LGP member {name:?} does not match its expected payload");
        }
    }

    let compressed = rebuilt.get(field_name)?;
    let editable = EditableField::from_compressed(&compressed)?;
    if editable.akao_id(akao_index)? != Some(song_id) {
        bail!("rebuilt field does not contain song ID {song_id} at AKAO entry {akao_index}");
    }
    let parsed = FLD::from_bytes(&compressed)?;
    let parsed_id = parsed
        .akao_entries
        .get(akao_index)
        .and_then(|entry| match entry {
            AkaoEntry::Akao(entry) | AkaoEntry::Kao(entry) | AkaoEntry::Aka(entry) => {
                entry.id.checked_sub(1)
            }
            AkaoEntry::Tutorial | AkaoEntry::Unmarked { .. } => None,
        });
    if parsed_id != Some(song_id) {
        bail!("FLD parser does not observe the requested AKAO song ID after rebuilding");
    }
    Ok(())
}

/// Removes a temporary archive created by the current operation.
fn remove_failed_temp(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        eprintln!(
            "failed to remove temporary archive {} after an error: {error}",
            path.display()
        );
    }
}
