//! Savemap autosave projection lives here.
//!
//! The snapshot stores the complete canonical binary block. Deserialization
//! validates the block before memory state changes.

use lifestream_formats::Savemap;

use serde::{Deserialize, Serialize};

mod savemap_serde;

/// Serialized state for [`Savemap`] autosaves.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct SavemapSnapshot(
    /// Savemap state serialized through its canonical binary representation.
    #[serde(with = "savemap_serde")]
    Savemap,
);

/// Autosave snapshot conversion of the savemap.
pub(crate) trait SavemapSnapshots {
    /// Creates an autosave snapshot from current savemap data.
    fn snapshot(&self) -> SavemapSnapshot;

    /// Applies an autosave snapshot to the savemap.
    fn apply_snapshot(&mut self, snapshot: SavemapSnapshot);
}

impl SavemapSnapshots for Savemap {
    /// Creates an autosave snapshot from current savemap data.
    fn snapshot(&self) -> SavemapSnapshot {
        SavemapSnapshot(self.clone())
    }

    /// Applies an autosave snapshot to the savemap.
    fn apply_snapshot(&mut self, snapshot: SavemapSnapshot) {
        *self = snapshot.0;
    }
}
