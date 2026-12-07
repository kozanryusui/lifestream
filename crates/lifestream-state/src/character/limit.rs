//! Limit selection transactions live here.
//!
//! The menu selects learned levels in persistent character records. A confirmed
//! selection clears the gauge even when the selected level stays unchanged.

use crate::{ActivePartySlot, FF7Memory};
use lifestream_formats::LimitLevel;

/// Reports whether a Limit selection changed the persistent record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitSelectionResult {
    /// The requested level is selected and its gauge is empty.
    Applied,
    /// The active-party slot contains no playable record.
    EmptySlot,
    /// The requested level contains no learned attacks.
    Unlearned,
}

impl FF7Memory {
    /// Selects a learned Limit level and clears the character's gauge.
    ///
    /// Selecting the current level also clears the gauge. Rejected selections
    /// leave every persistent value unchanged.
    pub fn select_limit_level(
        &mut self,
        slot: &ActivePartySlot,
        level: &LimitLevel,
    ) -> LimitSelectionResult {
        let Some(character) = self.savemap.party_slots.get(slot.index()).copied() else {
            return LimitSelectionResult::EmptySlot;
        };
        let Some(record) = self.character_record_mut(&character) else {
            return LimitSelectionResult::EmptySlot;
        };
        if !record.has_learned_limit_level(level) {
            return LimitSelectionResult::Unlearned;
        }
        record.limit_level = level.index() as u8 + 1;
        record.limit_bar_status = 0;
        LimitSelectionResult::Applied
    }
}
