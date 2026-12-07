//! Equip candidate filtering and comparison composition live here.
//!
//! Candidate identities are captured from occupied item slots in stable
//! savemap order. Names, eligibility, descriptions, and comparison values are
//! resolved from the catalog whenever dependent content is rebuilt.

use lifestream_app::resource::{EquipmentDefinition, EquipmentStats, ItemCatalog};
use lifestream_formats::{ItemInventorySlot, ITEM_SLOT_COUNT};
use lifestream_state::character_state::CharacterState;
use lifestream_state::ItemSlotIndex;
use lifestream_state::{EquipmentCategory, EquipmentId, FF7Memory};

/// Builds eligible equipment identities in stable savemap inventory order,
/// followed by the extended equipment of the save extension.
pub fn build(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    category: &EquipmentCategory,
    party_slot: &lifestream_state::ActivePartySlot,
) -> Vec<EquipmentId> {
    let Some(record) = memory.active_party_character(party_slot) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for index in 0..ITEM_SLOT_COUNT {
        let Some(ItemInventorySlot::Occupied(stack)) =
            ItemSlotIndex::new(index).map(|index| memory.item_inventory_slot(&index))
        else {
            continue;
        };
        let Some(id) = EquipmentId::from_inventory_item(&stack.item_id) else {
            continue;
        };
        let Some(definition) = catalog.equipment(&id) else {
            continue;
        };
        if &definition.category() == category && definition.can_equip(&record.character_id) {
            entries.push(id);
        }
    }
    // Extended equipment follows the native inventory, in the order it entered.
    for (id, _) in memory.extended_equipment() {
        let Some(definition) = catalog.equipment(&id) else {
            continue;
        };
        if &definition.category() == category && definition.can_equip(&record.character_id) {
            entries.push(id);
        }
    }
    entries
}

/// Resolves the selected character's equipped definition for `category`.
pub(crate) fn equipped(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &lifestream_state::ActivePartySlot,
    category: &EquipmentCategory,
) -> Option<EquipmentDefinition> {
    let character = CharacterState::party(memory, catalog, party_slot).ok()?;
    match category {
        EquipmentCategory::Weapon => Some(character.weapon),
        EquipmentCategory::Armor => Some(character.armor),
        EquipmentCategory::Accessory => character.accessory,
    }
}

/// Composes the seven current comparison values from equipped weapon and armor.
pub(crate) fn current_comparison(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &lifestream_state::ActivePartySlot,
) -> EquipmentStats {
    let Ok(character) = CharacterState::party(memory, catalog, party_slot) else {
        return EquipmentStats::default();
    };
    let weapon = &character.weapon.comparison;
    let armor = &character.armor.comparison;
    EquipmentStats {
        attack: weapon.attack,
        attack_percent: weapon.attack_percent,
        defense: armor.defense,
        defense_percent: armor.defense_percent,
        magic_attack: 0,
        magic_defense: armor.magic_defense,
        magic_defense_percent: armor.magic_defense_percent,
    }
}

/// Replaces the selected category's current comparison contribution.
pub(crate) fn proposed_comparison(
    current: &EquipmentStats,
    candidate: &lifestream_app::resource::EquipmentDefinition,
) -> EquipmentStats {
    let mut proposed = *current;
    match candidate.category() {
        EquipmentCategory::Weapon => {
            proposed.attack = candidate.comparison.attack;
            proposed.attack_percent = candidate.comparison.attack_percent;
        }
        EquipmentCategory::Armor => {
            proposed.defense = candidate.comparison.defense;
            proposed.defense_percent = candidate.comparison.defense_percent;
            proposed.magic_defense = candidate.comparison.magic_defense;
            proposed.magic_defense_percent = candidate.comparison.magic_defense_percent;
        }
        EquipmentCategory::Accessory => {}
    }
    proposed
}
