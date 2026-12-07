//! Publishes autosaves without exposing partial output or replacing existing files.
//!
//! [`publish_file`] writes the save through a synced temporary sibling and
//! creates the final name only when it does not exist yet.

use super::file::write_autosave_header;
use lifestream_app::publication::{publish_file, Publication};

use lifestream_state::autosave::AutosaveFile;

use anyhow::{anyhow, Result};
use std::path::Path;

/// Writes and publishes a save, leaving existing destinations untouched.
///
/// Publication requires hard-link support in the save directory.
pub(super) fn write_autosave_file_to_path(path: &Path, save: &AutosaveFile) -> Result<()> {
    publish_file(path, Publication::CreateNew, |file| {
        write_autosave_header(file)?;
        ciborium::ser::into_writer(save, file)
            .map_err(|error| anyhow!("failed to encode autosave payload: {error}"))
    })
}
