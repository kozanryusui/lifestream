//! Screen actions report presentation changes and host requests here.
//!
//! Item and Magic handlers return outcomes after updating their state or
//! completing a transaction. The host applies sounds and transition requests;
//! screens use the returned change to invalidate retained presentation data.

use lifestream_media::audio::SoundEffect;

/// Identifies data invalidated by an accepted screen action.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum MenuChange {
    /// Updates selectors or feedback while retaining memory-derived data.
    Presentation,
    /// Updates inventory ordering without changing character snapshots.
    Inventory,
    /// Updates character snapshots and any consumed inventory.
    Characters,
}

/// Describes an input action after its screen-owned logic finishes.
pub(super) enum ActionOutcome {
    /// Leaves selection, sound, and presentation unchanged.
    Unchanged,
    /// Refreshes affected presentation after applying screen-owned state changes.
    Refresh {
        /// Data invalidated by the completed action.
        change: MenuChange,
        /// Menu sound emitted by the host for this action.
        sound: SoundEffect,
    },
    /// Returns to Main after the host transition.
    ReturnToMain,
    /// Returns through Main and resumes the field after a successful action.
    ResumeField {
        /// Success sound emitted before the host starts closing.
        sound: SoundEffect,
    },
}
