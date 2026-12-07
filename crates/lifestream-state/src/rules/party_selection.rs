//! Party-selection transactions commit catalog-derived vitals here.
//!
//! Memory owns exchange validation and membership. Menu callers retain reserve
//! ordering and selectors while this module refreshes displayed character values.

use super::derived;
use crate::catalog::ItemCatalog;
use crate::FF7Memory;

use crate::{ActivePartySlot, PartySelectionPosition, PartySelectionResult, PartySelectionRoster};

/// Refreshes all available characters before party and reserve summaries are drawn.
pub fn prepare(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    let characters: Vec<_> = memory.available_characters().collect();
    for character in characters {
        derived::rebuild_character(memory, catalog, &character);
    }
}

/// Exchanges selection positions and commits the occupied party's derived vitals.
pub fn exchange(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    roster: &mut PartySelectionRoster,
    source: &PartySelectionPosition,
    destination: &PartySelectionPosition,
) -> PartySelectionResult {
    let result = memory.exchange_party_selection(roster, source, destination);
    if matches!(
        result,
        PartySelectionResult::Exchanged | PartySelectionResult::Inspect(_)
    ) {
        for slot in [
            ActivePartySlot::First,
            ActivePartySlot::Second,
            ActivePartySlot::Third,
        ] {
            derived::rebuild_party_member(memory, catalog, &slot);
        }
    }
    result
}
