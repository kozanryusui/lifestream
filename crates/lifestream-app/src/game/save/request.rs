//! Connects native save browsers to application load and write services.
//!
//! Browsers produce confirmed requests. The application captures or restores
//! scene state and emits outcomes after destination setup or file publication.

use super::NativeSaveFile;
use bevy::prelude::*;
use lifestream_formats::{PcSave, SaveSelection};
use lifestream_state::{PcSaveSlotIndex, SaveExtensionFile};

/// Requests activation of the browser's retained container and selected slot.
#[derive(Message)]
pub struct NativeLoadRequest {
    /// Container whose preview the player confirmed; consumed by the save service.
    pub save: PcSave,
    /// Checked zero-based slot within the retained container.
    pub slot: PcSaveSlotIndex,
    /// Side file read with the container; its matching slot entry loads with the slot.
    pub extension: SaveExtensionFile,
}

/// Reports native activation to the browser that owns the pending load.
///
/// A destination scene that fails to start sends no outcome. Its failure
/// removes the browser and returns to the title screen.
#[derive(Message)]
pub enum NativeLoadOutcome {
    /// Destination setup succeeded and gameplay can take ownership.
    Ready(
        /// Loaded destination, which selects how the browser reveals it.
        LoadedDestination,
    ),
    /// The save data could not be prepared; the browser remains at its
    /// selected slot. The application logs the source error.
    Failed,
}

/// Destination that a successful native load activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedDestination {
    /// A field, which the browser reveals by fading out its black overlay.
    Field,
    /// The world map, which fades in from black over the whole window by itself.
    World,
}

/// Requests a selected-slot write after the player confirms Yes.
#[derive(Message)]
pub struct NativeWriteRequest {
    /// Checked file identity retained by the browser.
    pub file: NativeSaveFile,
    /// Existing container, or absence observed when opening a new file.
    pub source: Option<PcSave>,
    /// Checked zero-based slot selected by the player.
    pub slot: PcSaveSlotIndex,
    /// First listed slot and visible row for the next Continue session.
    pub selection: SaveSelection,
}

/// Reports write completion to the browser that owns the pending request.
#[derive(Message)]
pub enum NativeWriteOutcome {
    /// Published container used to refresh previews without changing selection.
    Saved(
        /// Container supplied by the application after filesystem publication succeeds.
        Box<PcSave>,
    ),
    /// Publication failed; the existing file and browser data remain authoritative.
    Failed,
}
