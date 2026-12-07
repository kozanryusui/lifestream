//! Converts saved world control into a logical actor or retained vehicle chain.
//!
//! Save bytes enter here before scene restoration. Gameplay receives a checked
//! identity, and persistence converts it back only when writing a snapshot.

use crate::model::WorldModel;

use anyhow::Result;
use lifestream_formats::world::snapshot::SavedControl as SnapshotControl;

/// Identifies the saved controlled actor or a chocobo carried in the Highwind.
pub(crate) enum SavedControl {
    /// A model selected as player after world script initialization.
    Actor(WorldModel),
    /// Saved code 0x2b restores the chocobo and Highwind attachment chain.
    ChocoboInHighwind,
}

impl SavedControl {
    /// Checks the saved controlled actor of persistent world memory.
    pub fn from_saved(saved: &SnapshotControl) -> Result<Self> {
        Ok(match saved {
            SnapshotControl::Model(model) => Self::Actor(WorldModel::try_from(*model)?),
            SnapshotControl::ChocoboInHighwind => Self::ChocoboInHighwind,
        })
    }

    /// Returns the controlled actor for persistent world memory.
    pub fn to_saved(&self) -> SnapshotControl {
        match self {
            Self::Actor(model) => SnapshotControl::Model(u8::from(model)),
            Self::ChocoboInHighwind => SnapshotControl::ChocoboInHighwind,
        }
    }
}
