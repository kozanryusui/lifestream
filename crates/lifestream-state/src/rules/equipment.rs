//! Equip transaction integration lives here.
//!
//! Memory owns inventory exchange and materia ejection. This module resolves
//! catalog slot capacity and commits catalog-derived HP and MP maxima after
//! successful mutations.

use crate::{catalog::ItemCatalog, rules::derived, FF7Memory};

use crate::{ActivePartySlot, EquipmentCategory, EquipmentId, EquipmentMateriaCapacity};
use lifestream_formats::CharacterId;

/// Applies the selected typed transaction and rebuilds derived vitals.
///
/// Returns `false` when the catalog cannot resolve the equipment or memory
/// rejects the transaction.
pub fn equip_candidate(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    id: &EquipmentId,
) -> bool {
    let Some(definition) = catalog.equipment(id) else {
        return false;
    };
    let capacity = definition
        .materia_slots
        .as_ref()
        .map(EquipmentMateriaCapacity::from_slots);
    let result = match (definition.category(), capacity) {
        (EquipmentCategory::Weapon, Some(capacity)) => definition
            .as_weapon()
            .is_some_and(|weapon| memory.equip_weapon(party_slot, &weapon, &capacity)),
        (EquipmentCategory::Armor, Some(capacity)) => definition
            .as_armor()
            .is_some_and(|armor| memory.equip_armor(party_slot, &armor, &capacity)),
        (EquipmentCategory::Accessory, _) => definition
            .as_accessory()
            .is_some_and(|accessory| memory.equip_accessory(party_slot, &accessory)),
        // Weapons and armor without materia slots do not exist in the catalog.
        (_, None) => false,
    };
    if result {
        derived::rebuild_party_member(memory, catalog, party_slot);
    }
    result
}

/// Removes a party member's accessory and commits derived HP/MP maxima.
pub fn remove_accessory(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
) -> bool {
    if !memory.remove_accessory(party_slot) {
        return false;
    }
    derived::rebuild_party_member(memory, catalog, party_slot);
    true
}

/// Returns a character's materia and accessory to inventory and commits
/// derived HP/MP maxima.
///
/// Returns `false` when the character has no character record.
pub fn return_character_materia_and_accessory(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    character: &CharacterId,
) -> bool {
    if !memory.return_character_materia_and_accessory(character) {
        return false;
    }
    derived::rebuild_character(memory, catalog, character);
    true
}
