//! Field party ordering and membership transfers live here.
//!
//! Persistent script banks own field slots independently of menu slots. Typed
//! operations normalize empty entries, preserve surviving slot positions, and
//! leave playable entity selection to the field runtime.

use crate::FF7Memory;
use lifestream_formats::{CharacterId, PARTY_SLOT_COUNT};

/// Zero-based persistent bank index containing field party character IDs.
const FIELD_PARTY_BANK: usize = 1;
/// Byte offset of the first field party slot within its persistent bank.
const FIELD_PARTY_OFFSET: usize = 0x09;

/// Initializes persistent field slots to Cloud and two empty entries.
pub(crate) fn initialize_field_banks(banks: &mut [[u8; 256]; 5]) {
    banks[FIELD_PARTY_BANK][FIELD_PARTY_OFFSET] = 0;
    banks[FIELD_PARTY_BANK][FIELD_PARTY_OFFSET + 1] = 0xff;
    banks[FIELD_PARTY_BANK][FIELD_PARTY_OFFSET + 2] = 0xff;
}

/// Transfers membership while retaining the first destination slot of each survivor.
fn reconcile_membership(
    destination: &mut [CharacterId; PARTY_SLOT_COUNT],
    incoming: &[CharacterId; PARTY_SLOT_COUNT],
) {
    let previous = *destination;
    for (index, member) in destination.iter_mut().enumerate() {
        if matches!(member, CharacterId::Blocked)
            || !incoming.contains(member)
            || previous.iter().take(index).any(|earlier| earlier == member)
        {
            *member = CharacterId::None;
        }
    }
    for member in incoming {
        if matches!(member, CharacterId::None | CharacterId::Blocked)
            || destination.contains(member)
        {
            continue;
        }
        if let Some(empty) = destination
            .iter_mut()
            .find(|slot| matches!(slot, CharacterId::None))
        {
            *empty = *member;
        }
    }
}

impl FF7Memory {
    /// Decodes persistent field slots independently of menu ordering.
    ///
    /// Empty sentinels and invalid character bytes become [`CharacterId::None`].
    pub fn field_party_members(&self) -> [CharacterId; PARTY_SLOT_COUNT] {
        std::array::from_fn(|index| {
            match CharacterId::from_raw(
                self.field_banks[FIELD_PARTY_BANK][FIELD_PARTY_OFFSET + index],
            ) {
                Some(CharacterId::Blocked) | None => CharacterId::None,
                Some(character) => character,
            }
        })
    }

    /// Encodes field slots without changing menu membership or player control.
    ///
    /// Both empty variants encode as `0xff`. Call
    /// [`Self::reconcile_menu_party_from_field`] when a field mutation also
    /// transfers membership to menus.
    ///
    /// Sephiroth never leads: fields outside the flashback have no entity for
    /// him, so a field with him in the first slot has no controllable entity.
    /// He changes places with the next member when a change puts him first.
    /// The PHS never leaves him as the only member; a script change that does
    /// keeps him first.
    pub fn set_field_party_members(&mut self, mut members: [CharacterId; PARTY_SLOT_COUNT]) {
        if members[0] == CharacterId::Sephiroth && self.has_playable_sephiroth() {
            if let Some(next) = (1..PARTY_SLOT_COUNT)
                .find(|index| !matches!(members[*index], CharacterId::None | CharacterId::Blocked))
            {
                members.swap(0, next);
            }
        }
        for (index, member) in members.iter().enumerate() {
            self.field_banks[FIELD_PARTY_BANK][FIELD_PARTY_OFFSET + index] = match member {
                CharacterId::None | CharacterId::Blocked => 0xff,
                character => character.to_raw(),
            };
        }
    }

    /// Applies script-requested field ordering without selecting player control.
    ///
    /// [`CharacterId::Blocked`] represents operand `0xff`, accepting remaining
    /// members in their previous field order. [`CharacterId::None`] represents
    /// operand `0xfe`, forcing that destination empty.
    /// The caller transfers menu membership with [`Self::reconcile_menu_party_from_field`].
    pub fn replace_field_party(&mut self, mut requested: [CharacterId; PARTY_SLOT_COUNT]) {
        let previous = self.field_party_members();
        for member in previous {
            if matches!(member, CharacterId::None) || requested.contains(&member) {
                continue;
            }
            if let Some(empty) = requested
                .iter_mut()
                .find(|slot| matches!(slot, CharacterId::Blocked))
            {
                *empty = member;
            }
        }
        self.set_field_party_members(requested);
    }

    /// Transfers menu membership into field slots before field execution resumes.
    ///
    /// Surviving field members keep their first positions. Duplicates become
    /// empty slots. Additions fill holes in menu order. This operation does not
    /// select a playable entity.
    pub fn reconcile_field_party_from_menu(&mut self) {
        let mut members = self.field_party_members();
        reconcile_membership(&mut members, &self.savemap.party_slots);
        self.set_field_party_members(members);
    }

    /// Transfers field membership into menu slots and preserves PHS availability.
    ///
    /// Surviving menu members keep their first positions. Additions fill holes in
    /// field order, so field leader changes do not reorder menu survivors.
    pub fn reconcile_menu_party_from_field(&mut self) {
        let incoming = self.field_party_members();
        reconcile_membership(&mut self.savemap.party_slots, &incoming);
        for member in incoming {
            self.config.set_character_available(&member, true);
        }
    }
}
