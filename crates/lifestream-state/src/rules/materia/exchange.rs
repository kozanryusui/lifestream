//! Catalog-aware materia exchanges commit both characters' derived vitals.
//!
//! Memory validates restrictions and exchanges retained positions. This module
//! resolves every capacity before mutation and updates each affected record once.

use super::character_capacity;
use crate::catalog::ItemCatalog;
use crate::{rules::derived, FF7Memory};

use crate::{CharacterMateriaRow, CharacterMateriaSlot, EquipmentMateriaRow};
use lifestream_formats::CharacterId;

/// Exchanges compatible equipment positions and commits both records' HP/MP maxima.
pub fn exchange_slots(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    source: &CharacterMateriaSlot,
    destination: &CharacterMateriaSlot,
) -> bool {
    let Some(source_capacity) =
        character_capacity(memory, catalog, &source.character, &source.slot.row)
    else {
        return false;
    };
    let Some(destination_capacity) = character_capacity(
        memory,
        catalog,
        &destination.character,
        &destination.slot.row,
    ) else {
        return false;
    };
    if !memory.swap_character_materia_slots(
        source,
        &source_capacity,
        destination,
        &destination_capacity,
    ) {
        return false;
    }
    derived::rebuild_exchange_characters(
        memory,
        catalog,
        &source.character,
        &destination.character,
    );
    true
}

/// Exchanges compatible row positions and commits both records' HP/MP maxima.
pub fn exchange_rows(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    source: &CharacterMateriaRow,
    destination: &CharacterMateriaRow,
) -> bool {
    let Some(source_capacity) = character_capacity(memory, catalog, &source.character, &source.row)
    else {
        return false;
    };
    let Some(destination_capacity) =
        character_capacity(memory, catalog, &destination.character, &destination.row)
    else {
        return false;
    };
    if !memory.exchange_compatible_materia_rows(
        source,
        &source_capacity,
        destination,
        &destination_capacity,
    ) {
        return false;
    }
    derived::rebuild_exchange_characters(
        memory,
        catalog,
        &source.character,
        &destination.character,
    );
    true
}

/// Exchanges compatible loadout positions and commits both records' HP/MP maxima.
pub fn exchange_loadouts(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    source: &CharacterId,
    destination: &CharacterId,
) -> bool {
    let capacities = (
        character_capacity(memory, catalog, source, &EquipmentMateriaRow::Weapon),
        character_capacity(memory, catalog, source, &EquipmentMateriaRow::Armor),
        character_capacity(memory, catalog, destination, &EquipmentMateriaRow::Weapon),
        character_capacity(memory, catalog, destination, &EquipmentMateriaRow::Armor),
    );
    let (
        Some(source_weapon),
        Some(source_armor),
        Some(destination_weapon),
        Some(destination_armor),
    ) = capacities
    else {
        return false;
    };
    if !memory.exchange_compatible_materia_loadouts(
        source,
        &source_weapon,
        &source_armor,
        destination,
        &destination_weapon,
        &destination_armor,
    ) {
        return false;
    }
    derived::rebuild_exchange_characters(memory, catalog, source, destination);
    true
}
