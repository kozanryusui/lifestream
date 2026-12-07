//! Defines the current Lifestream autosave payload and format identity.
//!
//! The engine and conversion tools serialize these types with the same schema.
//! Filesystem publication, runtime placement, and legacy migration belong to
//! callers. Deserialization validates memory-region dimensions; destination
//! availability is checked by the host when loading the destination.

use crate::{FF7MemorySnapshot, WorldResourceSelection};

use serde::{Deserialize, Serialize};

/// Byte marker identifying Lifestream autosave files.
pub const SAVE_MAGIC: [u8; 10] = *b"LIFESTREAM";

/// Current header and payload schema version.
pub const SAVE_FORMAT_VERSION: u16 = 9;

/// Memory and destination payload stored after the autosave header.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutosaveFile {
    /// Memory snapshot installed before destination initialization.
    pub memory: FF7MemorySnapshot,
    /// Destination activated after memory restoration.
    pub target: AutosaveTarget,
}

/// Selects field placement or world initialization context.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "location", rename_all = "snake_case")]
pub enum AutosaveTarget {
    /// Loads a field and applies its optional spawn placement.
    Field(SaveTargetLocation),
    /// Restores world placement using the selected scene resources.
    WorldResume {
        /// Resources selected when the saved world scene was created.
        selection: WorldResourceSelection,
    },
    /// Loads the world from an incoming field destination with saved memory.
    WorldFieldArrival {
        /// Incoming world destination supplied by the source field.
        destination: u16,
    },
}

/// Field identity and placement recorded when a destination becomes ready.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTargetLocation {
    /// Raw destination index in the installation's maplist.
    pub target_map_id: u16,
    /// Destination archive name resolved from the installation's maplist.
    pub target_field_name: String,
    /// Explicit placement, or [`None`] when field scripts place the player.
    pub spawn: Option<SaveTargetSpawn>,
}

/// Explicit player placement in the destination field.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SaveTargetSpawn {
    /// Target X coordinate in field units in Bevy field space.
    pub x: i16,
    /// Target Y coordinate in field units in Bevy field space.
    pub y: i16,
    /// Triangle id that must refer to the destination field's walkmesh.
    pub walkmesh: u16,
    /// Facing direction encoded as `0..=255` over a full turn.
    pub direction: u8,
}
