//! Defines result phases and fixed presentation samples.
//!
//! The result controller owns these scene components through teardown. Rendering
//! consumes motion and gil samples; source return waits for completion.

use bevy::prelude::*;

/// Owns result progression after ending permits display or source return.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component, Clone, Debug)]
pub(crate) enum ResultProgress {
    /// Opens the EXP and AP panels before admitting display input.
    OpeningExperience,
    /// Waits for fresh input to start EXP display and growth notices.
    AwaitExperience,
    /// Advances or accelerates displayed EXP toward already-committed records.
    Experience,
    /// Opens gil and drop selection after the EXP screen advances.
    OpeningLoot,
    /// Credits gil and admits drop selection until Continue succeeds.
    Loot,
    /// Closes the result screen after selected drops commit.
    Closing,
    /// Permits source return after result work finishes or rewards are suppressed.
    Complete,
    /// Holds source return after result state loses a required owner.
    Fault {
        /// Result-controller diagnostic retained until scene teardown.
        description: String,
    },
}

/// Supplies interpolated panel motion between fixed result updates.
#[derive(Component, Debug)]
pub(crate) struct ResultMotion {
    /// Controller sample before the latest tick, in native slide units above the open value20.
    pub previous: f32,
    /// Controller sample after the latest tick, clamped to 0..=80 slide units.
    pub current: f32,
}

/// Retains gil left to credit through the result screen.
#[derive(Component, Debug)]
pub(crate) struct GilCounter {
    /// Proposal-owned gil units yet to be credited; zero latches monetary completion.
    pub remaining: u64,
}

/// Supplies semantic input to the result owner.
pub(crate) enum ResultAction {
    /// Starts or accelerates EXP, selects a drop, or continues from loot.
    Confirm,
    /// Moves toward Take All through present drop rows.
    Previous,
    /// Moves toward Continue through present drop rows.
    Next,
    /// Starts or accelerates EXP without activating a loot selection.
    Other,
}
