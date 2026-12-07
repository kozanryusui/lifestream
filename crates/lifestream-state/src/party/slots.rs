//! Menu and battle party slot access and mutations live here.
//!
//! Party operations preserve PHS availability and reject mutations that target
//! empty or non-playable records. Field ordering remains independent until
//! membership transfers through [`FF7Memory::reconcile_field_party_from_menu`].

use crate::{character, FF7Memory};
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, CharacterId, PARTY_SLOT_COUNT};

/// Identifies a savemap active-party slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePartySlot {
    /// First active-party position.
    First,
    /// Second active-party position.
    Second,
    /// Third active-party position.
    Third,
}

impl ActivePartySlot {
    /// Returns the zero-based savemap party-slot index.
    pub fn index(&self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
            Self::Third => 2,
        }
    }
}

/// Reports the result of an active-party mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyMutationResult {
    /// Requested party mutation was applied.
    Applied,
    /// Addressed party slot contains no playable character record.
    EmptySlot,
}

impl FF7Memory {
    /// Resets menu membership and PHS availability to Cloud without changing field order.
    pub fn reset_menu_party(&mut self) {
        self.savemap.party_slots = [CharacterId::Cloud, CharacterId::None, CharacterId::None];
        self.config.available_characters_mask = 1;
    }

    /// Returns the first active party slot.
    pub fn party_first(&self) -> CharacterId {
        self.savemap.party_slots[0]
    }

    /// Returns the second active party slot.
    pub fn party_second(&self) -> CharacterId {
        self.savemap.party_slots[1]
    }

    /// Returns the third active party slot.
    pub fn party_third(&self) -> CharacterId {
        self.savemap.party_slots[2]
    }

    /// Returns all active party members.
    pub fn party_members(&self) -> [CharacterId; PARTY_SLOT_COUNT] {
        self.savemap.party_slots
    }

    /// Replaces all active party members and preserves PHS availability.
    pub fn set_party_members(&mut self, members: [CharacterId; PARTY_SLOT_COUNT]) {
        self.savemap.party_slots = members;
        character::ensure_active_party_available(self);
    }

    /// Returns the playable character record occupying `slot`.
    pub fn active_party_character(&self, slot: &ActivePartySlot) -> Option<&CharacterRecord> {
        let members = self.savemap.party_slots;
        self.character_record(members.get(slot.index())?)
    }

    /// Swaps two occupied active-party slots and preserves PHS availability.
    pub fn swap_active_party_slots(
        &mut self,
        source: &ActivePartySlot,
        destination: &ActivePartySlot,
    ) -> PartyMutationResult {
        if self.active_party_character(source).is_none()
            || self.active_party_character(destination).is_none()
        {
            return PartyMutationResult::EmptySlot;
        }
        let mut members = self.savemap.party_slots;
        members.swap(source.index(), destination.index());
        self.set_party_members(members);
        PartyMutationResult::Applied
    }

    /// Toggles the battle row for the character occupying `slot`.
    pub fn toggle_active_party_row(&mut self, slot: &ActivePartySlot) -> PartyMutationResult {
        let members = self.savemap.party_slots;
        let Some(record) = members
            .get(slot.index())
            .and_then(|character| self.character_record_mut(character))
        else {
            return PartyMutationResult::EmptySlot;
        };
        record.row = record.row.toggled();
        PartyMutationResult::Applied
    }
}
