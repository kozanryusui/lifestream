//! Catalog-aware materia installation and removal live here.
//!
//! Operations validate equipment capacity before memory mutation and commit
//! affected HP/MP maxima before returning. Input handlers own selection and sounds.
//! Field script requests for Yuffie's materia theft and for the materia set
//! checks and rewards also run here.

pub mod exchange;

use super::derived;
use crate::catalog::ItemCatalog;

use crate::{
    ActivePartySlot, CharacterMateriaSlot, EquipmentId, EquipmentMateriaCapacity,
    EquipmentMateriaRow, EquipmentMateriaSlot, FF7Memory, MateriaInstance, MateriaStockIndex,
};
use lifestream_formats::{CharacterId, MateriaId};
use lifestream_types::MateriaType;
use std::collections::HashSet;

/// Resolves the selected party member's equipment capacity from the catalog.
pub fn capacity(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    row: &EquipmentMateriaRow,
) -> Option<EquipmentMateriaCapacity> {
    let record = memory.active_party_character(party_slot)?;
    character_capacity(memory, catalog, &record.character_id, row)
}

/// Resolves a character's equipment capacity from the catalog.
pub fn character_capacity(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    character: &CharacterId,
    row: &EquipmentMateriaRow,
) -> Option<EquipmentMateriaCapacity> {
    let record = memory.character_record(character)?;
    let id = match row {
        EquipmentMateriaRow::Weapon => EquipmentId::weapon(&record.weapon),
        EquipmentMateriaRow::Armor => EquipmentId::armor(&record.armor),
    };
    let slots = catalog.equipment(&id)?.materia_slots.as_ref()?;
    Some(EquipmentMateriaCapacity::from_slots(slots))
}

/// Removes installed materia and commits the owning character's derived vitals.
///
/// Returns `false` without mutation when the catalog or memory rejects removal.
pub fn remove_character_socket(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    location: &CharacterMateriaSlot,
) -> bool {
    let Some(capacity) =
        character_capacity(memory, catalog, &location.character, &location.slot.row)
    else {
        return false;
    };
    if !memory.remove_equipped_materia_to_stock(location, &capacity) {
        return false;
    }
    derived::rebuild_character(memory, catalog, &location.character);
    true
}

/// Removes a party member's installed materia and commits derived vitals.
pub fn remove_socket(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    slot: &EquipmentMateriaSlot,
) -> bool {
    let Some(record) = memory.active_party_character(party_slot) else {
        return false;
    };
    let location = CharacterMateriaSlot {
        character: record.character_id,
        slot: slot.clone(),
    };
    remove_character_socket(memory, catalog, &location)
}

/// Swaps installed and stock materia and commits the character's derived vitals.
///
/// Returns `false` without mutation when the catalog or memory rejects the swap.
pub fn swap_character_stock(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    location: &CharacterMateriaSlot,
    stock: &MateriaStockIndex,
) -> bool {
    let Some(capacity) =
        character_capacity(memory, catalog, &location.character, &location.slot.row)
    else {
        return false;
    };
    if !memory.swap_character_materia_with_stock(location, &capacity, stock) {
        return false;
    }
    derived::rebuild_character(memory, catalog, &location.character);
    true
}

/// Swaps a party member's installed and stock materia and commits derived vitals.
pub fn swap_stock(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    slot: &EquipmentMateriaSlot,
    stock: &MateriaStockIndex,
) -> bool {
    let Some(record) = memory.active_party_character(party_slot) else {
        return false;
    };
    let location = CharacterMateriaSlot {
        character: record.character_id,
        slot: slot.clone(),
    };
    swap_character_stock(memory, catalog, &location, stock)
}

/// Removes a party member's loadout and commits derived vitals.
///
/// Returns `false` for an absent character or locked materia. Stock replacement
/// follows memory's removal policy, including when stock is full.
pub fn remove_all(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
) -> bool {
    if memory.is_materia_locked() {
        return false;
    }
    let Some(record) = memory.active_party_character(party_slot) else {
        return false;
    };
    let character = record.character_id;
    memory.remove_all_equipped_materia(&character);
    derived::rebuild_character(memory, catalog, &character);
    true
}

/// Moves materia into Yuffie's stolen-materia table and commits derived vitals.
pub fn steal_for_yuffie(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    memory.steal_materia_for_yuffie();
    rebuild_available(memory, catalog);
}

/// Gives Yuffie's stolen materia back to the characters or the stock and
/// commits derived vitals.
pub fn return_stolen(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    memory.return_stolen_materia(|id| {
        catalog
            .equipment(id)?
            .materia_slots
            .as_ref()
            .map(EquipmentMateriaCapacity::from_slots)
    });
    rebuild_available(memory, catalog);
}

/// Commits the derived vitals of every PHS-available character.
fn rebuild_available(memory: &mut FF7Memory, catalog: &ItemCatalog) {
    let characters: Vec<CharacterId> = memory.available_characters().collect();
    for character in &characters {
        derived::rebuild_character(memory, catalog, character);
    }
}

/// Magic materia ids that the Master Magic exchange requires mastered.
const MAGIC_SET: [u8; 21] = [
    0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x40, 0x41,
    0x44, 0x45, 0x46, 0x47, 0x48,
];
/// Summon materia ids that the Master Summon exchange requires mastered.
const SUMMON_SET: [u8; 16] = [
    0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
];
/// Command materia ids that the Master Command exchange requires mastered.
const COMMAND_SET: [u8; 7] = [0x24, 0x25, 0x27, 0x28, 0x29, 0x2A, 0x2B];
/// Bahamut and Neo Bahamut, which the Bahamut ZERO reward requires at any AP.
const BAHAMUT_SET: [u8; 2] = [0x51, 0x55];
/// Returns the materia ids of `set` and whether they must be mastered.
fn materia_set(set: &MateriaType) -> (Vec<MateriaId>, bool) {
    let (raw, mastered): (&[u8], bool) = match set {
        MateriaType::Magic => (&MAGIC_SET, true),
        MateriaType::Summon => (&SUMMON_SET, true),
        MateriaType::Command => (&COMMAND_SET, true),
        MateriaType::Bahamut => (&BAHAMUT_SET, false),
    };
    (
        raw.iter().filter_map(|id| MateriaId::new(*id)).collect(),
        mastered,
    )
}

/// Stores whether the party owns every materia of `set` in the script
/// variable that field scripts read after the check.
///
/// The party covers the sockets of PHS-available characters and the stock.
pub fn check_set(memory: &mut FF7Memory, set: &MateriaType) {
    let (ids, mastered) = materia_set(set);
    let owned = memory.owns_all_materia(&ids, mastered);
    memory.set_materia_set_owned(owned);
}

/// Stores whether every materia of `set` is owned at any AP or in `received`
/// in the script variable that field scripts read after the check.
///
/// `received` holds the materia that the player ever got, so sold and lost
/// ones count.
///
/// Randomizer games use it for the magic, summon and command sets, whose
/// original check counts mastered materia only.
pub fn check_owned_set(memory: &mut FF7Memory, set: &MateriaType, received: &HashSet<MateriaId>) {
    let (mut ids, _) = materia_set(set);
    ids.retain(|id| !received.contains(id));
    let owned = memory.owns_all_materia(&ids, false);
    memory.set_materia_set_owned(owned);
}

/// Exchanges the mastered materia of `set` for its reward and commits derived vitals.
///
/// Removes one mastered materia per id of the magic, summon and command sets;
/// the Bahamut set keeps its materia. The reward joins the stock at zero AP
/// and is lost when the stock is full. The caller checks ownership first.
pub fn exchange_set(memory: &mut FF7Memory, catalog: &ItemCatalog, set: &MateriaType) {
    let (ids, mastered) = materia_set(set);
    if mastered {
        for id in &ids {
            memory.remove_mastered_materia(id);
        }
    }
    let reward = match set {
        MateriaType::Magic => 0x49,
        MateriaType::Summon => 0x5A,
        MateriaType::Command => 0x30,
        MateriaType::Bahamut => 0x58,
    };
    if let Some(id) = MateriaId::new(reward) {
        memory.add_materia(MateriaInstance::Unmastered { id, ap: 0 });
    }
    rebuild_available(memory, catalog);
}
