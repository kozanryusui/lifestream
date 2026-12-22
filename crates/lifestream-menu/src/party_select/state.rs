//! Party-selection interaction state lives here.
//!
//! The party session owns ordinary PHS state; scripted selection inserts the
//! same type as a resource. Memory owns party membership and character records.

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_localization::Localization;
use lifestream_state::{
    ActivePartySlot, FF7Memory, PartySelectionPosition, PartySelectionRoster, ReserveSlot,
};
use lifestream_types::{PartySelectMode, PartySelectPartySize, SplitThreeGroupsPartySize};

/// Identifies the selector retained during inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionRegion {
    /// Selects one of three party positions, including empty positions.
    Party,
    /// Selects a cell of the three-by-three reserve grid.
    Reserve,
}

/// Owns temporary party-selection state until its screen closes.
#[derive(Resource, Debug)]
pub(crate) struct PartySelectState {
    /// Reserve ordering authoritative for this open screen.
    pub(super) roster: PartySelectionRoster,
    /// Active selector retained while inspecting a character.
    pub(super) region: SelectionRegion,
    /// Zero-based party row in `0..3`.
    pub(super) party_index: usize,
    /// Row-major reserve cell in `0..9`.
    pub(super) reserve_index: usize,
    /// Latched source until a successful exchange or local cancellation.
    pub(super) source: Option<PartySelectionPosition>,
    /// Inspected character while the reserve grid is replaced with details.
    pub(super) inspection: Option<CharacterId>,
    /// Scripted wording and required size, or ordinary PHS when absent.
    pub(super) mode: Option<PartySelectMode>,
    /// Real elapsed seconds used by the scripted help alternation.
    pub(super) elapsed: f32,
    /// Help phase last rendered, changing every 128 native 60 Hz menu frames.
    pub(super) help_phase: bool,
    /// Characters available when the screen opened; selection swaps do not
    /// change it.
    available: usize,
}

impl PartySelectState {
    /// Initializes party focus and collects available reserve characters.
    pub(crate) fn new(memory: &FF7Memory, mode: Option<PartySelectMode>) -> Self {
        Self {
            roster: PartySelectionRoster::new(memory),
            region: SelectionRegion::Party,
            party_index: 0,
            reserve_index: 0,
            source: None,
            inspection: None,
            mode,
            elapsed: 0.0,
            help_phase: false,
            available: memory.available_characters().count(),
        }
    }

    /// Resolves the selector into a validated party or reserve position.
    pub(super) fn position(&self) -> Option<PartySelectionPosition> {
        match self.region {
            SelectionRegion::Party => Some(PartySelectionPosition::Party(match self.party_index {
                0 => ActivePartySlot::First,
                1 => ActivePartySlot::Second,
                _ => ActivePartySlot::Third,
            })),
            SelectionRegion::Reserve => {
                ReserveSlot::new(self.reserve_index).map(PartySelectionPosition::Reserve)
            }
        }
    }

    /// Resolves the party count that the help text asks for.
    ///
    /// A party split selects the later parties from the characters that the
    /// earlier selects left available. With fewer characters available than
    /// the size of a split mode or of the PHS, the count is the number of those
    /// characters.
    pub(super) fn required_size(&self) -> usize {
        match &self.mode {
            Some(PartySelectMode::Standard {
                required_size: PartySelectPartySize::One,
            }) => 1,
            Some(PartySelectMode::Standard {
                required_size: PartySelectPartySize::Two,
            }) => 2,
            Some(PartySelectMode::SplitIntoThreeGroups {
                required_size: SplitThreeGroupsPartySize::Two,
            }) => self.available.min(2),
            Some(PartySelectMode::SplitIntoTwoGroups)
            | Some(PartySelectMode::SplitIntoThreeGroups { .. })
            | None => self.available.min(3),
            _ => 3,
        }
    }

    /// Returns whether a party of `occupied` members closes the screen.
    ///
    /// The selects of a party split close on 1 member up to
    /// [`Self::required_size`], so that a roster with fewer characters than
    /// the original split sizes cannot block the split. The other modes close
    /// only on [`Self::required_size`] members.
    pub(super) fn closes_with(&self, occupied: usize) -> bool {
        match &self.mode {
            Some(PartySelectMode::SplitIntoTwoGroups)
            | Some(PartySelectMode::SplitIntoThreeGroups { .. }) => {
                (1..=self.required_size()).contains(&occupied)
            }
            _ => occupied == self.required_size(),
        }
    }

    /// Returns the instruction selected by mode and elapsed help phase.
    pub(super) fn help(&self, text: &Localization) -> &'static str {
        if self.mode.is_none() || self.help_phase {
            // A split closes on one to its required size of members.
            if matches!(
                self.mode,
                Some(
                    PartySelectMode::SplitIntoTwoGroups
                        | PartySelectMode::SplitIntoThreeGroups { .. }
                )
            ) {
                return text.lifestream.party_select.party_of_one_or_more;
            }
            return match self.required_size() {
                1 => text.lifestream.party_select.party_of_one,
                2 => text.game.party_select.party_of_two,
                _ => text.game.party_select.party_of_three,
            };
        }
        match self.mode {
            Some(PartySelectMode::SplitIntoTwoGroups) => text.game.party_select.split_two,
            Some(PartySelectMode::SplitIntoThreeGroups { .. }) => {
                text.game.party_select.split_three
            }
            _ => text.game.party_select.select_start,
        }
    }
}
