//! Catalog-derived character HP/MP commits live here.
//!
//! Equipment and materia transactions call this module after memory accepts a
//! mutation. Character records remain authoritative while the engine catalog
//! supplies effects used by [`character`](crate::character_state).

use crate::character_state::character_derived_vitals;
use crate::{catalog::ItemCatalog, FF7Memory};

use crate::ActivePartySlot;
use lifestream_formats::CharacterId;

/// Recalculates and commits a playable character's HP and MP maxima.
pub fn rebuild_character(memory: &mut FF7Memory, catalog: &ItemCatalog, character: &CharacterId) {
    let Some(record) = memory.character_record(character) else {
        return;
    };
    let vitals = character_derived_vitals(catalog, record);
    let _ = memory.apply_character_derived_vitals_for_character(character, &vitals);
}

/// Recalculates and commits the selected party member's HP and MP maxima.
pub(super) fn rebuild_party_member(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
) {
    let Some(record) = memory.active_party_character(party_slot) else {
        return;
    };
    let character = record.character_id;
    rebuild_character(memory, catalog, &character);
}

/// Rebuilds the distinct characters affected by an exchange.
pub(super) fn rebuild_exchange_characters(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    source: &CharacterId,
    destination: &CharacterId,
) {
    rebuild_character(memory, catalog, source);
    if destination != source {
        rebuild_character(memory, catalog, destination);
    }
}
