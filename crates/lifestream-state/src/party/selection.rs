//! Checked party selection exchanges live here.
//!
//! Menus own a temporary reserve roster. This module validates exchanges and
//! commits menu-party membership immediately without changing field order.

use crate::{ActivePartySlot, FF7Memory};
use lifestream_formats::CharacterId;

/// Identifies a position in the nine-cell reserve roster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReserveSlot(
    /// Zero-based cell index in row-major order, always below nine.
    usize,
);

impl ReserveSlot {
    /// Validates a row-major reserve cell index.
    pub fn new(index: usize) -> Option<Self> {
        (index < 9).then_some(Self(index))
    }

    /// Returns the row-major cell index for menu placement.
    pub fn index(&self) -> usize {
        self.0
    }
}

/// Identifies either side of a party-selection exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartySelectionPosition {
    /// Addresses a persistent menu-party position.
    Party(
        /// Persistent menu-party slot owned by memory.
        ActivePartySlot,
    ),
    /// Addresses a temporary reserve position.
    Reserve(
        /// Validated cell owned by the temporary roster.
        ReserveSlot,
    ),
}

/// Retains reserve ordering for an open party-selection screen.
#[derive(Debug)]
pub struct PartySelectionRoster {
    /// Available nonparty characters in row-major cells; empty positions persist during selection.
    pub reserves: [Option<CharacterId>; 9],
}

impl PartySelectionRoster {
    /// Collects available nonparty characters in identity order, followed by empty cells.
    pub fn new(memory: &FF7Memory) -> Self {
        let party = memory.party_members();
        let mut available = memory
            .available_characters()
            .filter(|id| !party.contains(id));
        Self {
            reserves: std::array::from_fn(|_| available.next()),
        }
    }

    /// Resolves an occupied selection position against current memory.
    pub fn character<'a>(
        &'a self,
        memory: &'a FF7Memory,
        position: &PartySelectionPosition,
    ) -> Option<&'a CharacterId> {
        match position {
            PartySelectionPosition::Party(slot) => memory
                .savemap
                .party_slots
                .get(slot.index())
                .filter(|id| memory.character_record(id).is_some()),
            PartySelectionPosition::Reserve(slot) => self.reserves.get(slot.0)?.as_ref(),
        }
    }
}

/// Reports the result of a validated party-selection exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartySelectionResult {
    /// Both positions have exchanged contents, including empty positions.
    Exchanged,
    /// The selected character is unchanged and can be inspected.
    Inspect(
        /// Occupied identity whose record supplies the inspection.
        CharacterId,
    ),
    /// A selected character is locked against selection.
    Locked,
    /// The roster contains an unavailable, invalid, or duplicate character.
    InvalidRoster,
}

impl FF7Memory {
    /// Exchanges unlocked positions and preserves roster membership and field order.
    ///
    /// Rejections leave both persistent party and temporary reserves unchanged.
    /// Selecting the same occupied character requests inspection without mutation.
    /// An exchange that leaves Sephiroth as the only party member answers
    /// [`PartySelectionResult::Locked`].
    pub fn exchange_party_selection(
        &mut self,
        roster: &mut PartySelectionRoster,
        source: &PartySelectionPosition,
        destination: &PartySelectionPosition,
    ) -> PartySelectionResult {
        let source_id = roster.character(self, source).cloned();
        let destination_id = roster.character(self, destination).cloned();
        if source_id
            .iter()
            .chain(destination_id.iter())
            .any(|id| self.is_character_locked(id))
        {
            return PartySelectionResult::Locked;
        }
        let mut seen = Vec::new();
        for id in self
            .savemap
            .party_slots
            .iter()
            .filter(|id| !matches!(id, CharacterId::None | CharacterId::Blocked))
            .chain(roster.reserves.iter().filter_map(Option::as_ref))
        {
            if self.character_record(id).is_none()
                || !self.is_character_available(id)
                || seen.contains(id)
            {
                return PartySelectionResult::InvalidRoster;
            }
            seen.push(*id);
        }
        if source_id == destination_id {
            return source_id.map_or(
                PartySelectionResult::Exchanged,
                PartySelectionResult::Inspect,
            );
        }
        // Sephiroth has no field entity outside the flashback, so a party of
        // him alone has no field leader.
        let mut party = self.savemap.party_slots;
        for (position, replacement) in [(source, destination_id), (destination, source_id)] {
            if let PartySelectionPosition::Party(slot) = position {
                if let Some(target) = party.get_mut(slot.index()) {
                    *target = replacement.unwrap_or(CharacterId::None);
                }
            }
        }
        let members = party
            .iter()
            .filter(|id| !matches!(id, CharacterId::None | CharacterId::Blocked));
        if members.clone().count() == 1 && members.clone().any(|id| *id == CharacterId::Sephiroth) {
            return PartySelectionResult::Locked;
        }
        // Both typed positions are bounded before either persistent or temporary storage changes.
        for (position, replacement) in [(source, destination_id), (destination, source_id)] {
            match position {
                PartySelectionPosition::Party(slot) => {
                    if let Some(target) = self.savemap.party_slots.get_mut(slot.index()) {
                        *target = replacement.unwrap_or(CharacterId::None);
                    }
                }
                PartySelectionPosition::Reserve(slot) => {
                    if let Some(target) = roster.reserves.get_mut(slot.0) {
                        *target = replacement;
                    }
                }
            }
        }
        PartySelectionResult::Exchanged
    }
}
