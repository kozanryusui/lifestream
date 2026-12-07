//! New Game+ carries progress of a finished save into a fresh game.
//!
//! A save qualifies after the party reunion at the bottom of the Northern
//! Crater. [`FF7Memory::carry_over_from`] copies the selected inventory and gil
//! into fresh memory and stores the selected character progress as
//! [`CarriedCharacter`] entries in the save extension. The host applies an
//! entry when its character joins through name entry, and applies Cloud's
//! entry when the game starts because Cloud never joins. Entries stay in the
//! save extension until they are applied, so they persist through saves.
//!
//! # Carried characters
//!
//! | Character | Carried when |
//! | --- | --- |
//! | Cloud, Barret, Tifa, Aeris, Red XIII, Cid | always |
//! | Yuffie, Cait Sith, Vincent | the source save has them available in PHS |
//!
//! Young Cloud and Sephiroth are never carried. Characters that are not
//! carried join through their normal join rule.

use crate::{BankId, EquipmentCategory, EquipmentId, FF7Memory};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, CharacterId, ItemId, LimitAttackSlot, LimitLevel,
    SAVEMAP_CHARACTER_RECORD_SIZE,
};

use serde::{de::Error as _, ser::Error as _, Deserialize, Deserializer, Serialize, Serializer};

/// Game moment that field `las4_1` sets before the party reaches the reunion.
const REUNION_GAME_MOMENT: u16 = 1998;
/// Bank 3 byte address of the reunion flag in bit 0.
///
/// Field `las4_0`, entity 0, script 0 sets the bit after the reunion scene.
/// The player can save afterwards in field `las4_1`.
const REUNION_FLAGS: u8 = 0x8D;
/// Highest raw item identity of the regular item range; equipment follows it.
const LAST_REGULAR_ITEM: u16 = 0x7F;
/// Characters that every qualifying save has recruited.
const PERMANENT_MEMBERS: [CharacterId; 6] = [
    CharacterId::Cloud,
    CharacterId::Barret,
    CharacterId::Tifa,
    CharacterId::Aeris,
    CharacterId::RedXIII,
    CharacterId::Cid,
];
/// Characters that a qualifying save may not have recruited.
const OPTIONAL_MEMBERS: [CharacterId; 3] = [
    CharacterId::Yuffie,
    CharacterId::CaitSith,
    CharacterId::Vincent,
];

/// Selects the categories that a New Game+ start copies from the source save.
///
/// The carry-over window produces it; [`FF7Memory::carry_over_from`] consumes
/// it once when the new game starts. Every category starts deselected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CarryOverSelection {
    /// Adds equipped and stocked weapons and armor to the inventory.
    pub equipment: bool,
    /// Adds equipped and stocked accessories to the inventory.
    pub accessories: bool,
    /// Adds equipped and stocked materia, with AP, to the materia stock.
    pub materia: bool,
    /// Adds the regular items of the inventory; key items are flags and stay behind.
    pub items: bool,
    /// Replaces the starting gil with the source gil.
    pub gil: bool,
    /// Carries the source stat bonuses of each carried character.
    pub sources: bool,
    /// Carries the level, EXP and base stats of each carried character.
    pub levels: bool,
    /// Carries the Limit level, learned Limits and Limit counters of each carried character.
    pub limits: bool,
}

/// Holds the source record of a carried character until the character joins.
///
/// [`FF7Memory::carry_over_from`] creates the entry. The host applies it with
/// [`Self::apply`] when the character joins and then removes it with
/// [`FF7Memory::remove_carried_character`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedCharacter {
    /// Character that receives the values.
    pub character: CharacterId,
    /// Character record of the source save.
    #[serde(
        serialize_with = "serialize_record",
        deserialize_with = "deserialize_record"
    )]
    pub record: CharacterRecord,
    /// Whether the level, EXP and base stats replace the join level.
    pub levels: bool,
    /// Whether the source stat bonuses replace the joined values.
    pub sources: bool,
    /// Whether the Limit level, learned Limits and Limit counters replace the joined values.
    pub limits: bool,
}

impl CarriedCharacter {
    /// Writes the selected carried values into `record`.
    ///
    /// The caller recalculates the HP and MP maxima afterwards because they
    /// depend on equipment. Learned Limits are added to the Limits that
    /// `record` already knows.
    pub fn apply(&self, record: &mut CharacterRecord) {
        let source = &self.record;
        if self.levels {
            record.level = source.level;
            record.exp_current = source.exp_current;
            record.exp_to_next = source.exp_to_next;
            record.level_progress_bar = source.level_progress_bar;
            record.strength = source.strength;
            record.vitality = source.vitality;
            record.magic = source.magic;
            record.spirit = source.spirit;
            record.dexterity = source.dexterity;
            record.luck = source.luck;
            record.hp_base = source.hp_base;
            record.mp_base = source.mp_base;
        }
        if self.sources {
            record.strength_bonus = source.strength_bonus;
            record.vitality_bonus = source.vitality_bonus;
            record.magic_bonus = source.magic_bonus;
            record.spirit_bonus = source.spirit_bonus;
            record.dexterity_bonus = source.dexterity_bonus;
            record.luck_bonus = source.luck_bonus;
        }
        if self.limits {
            record.limit_level = source.limit_level;
            record.kill_count = source.kill_count;
            record.limit_usage_count = source.limit_usage_count;
            for level in LimitLevel::ALL {
                for slot in LimitAttackSlot::ALL {
                    if source.has_learned_limit(&level, &slot) {
                        record.learn_limit(&level, &slot);
                    }
                }
            }
        }
    }
}

impl FF7Memory {
    /// Reports whether this save can start a New Game+.
    ///
    /// The save qualifies once the party reunion at the bottom of the Northern
    /// Crater has played.
    pub fn qualifies_for_new_game_plus(&self) -> bool {
        self.game_moment() >= REUNION_GAME_MOMENT
            && self.read_u8(&BankId::Bank3U8, REUNION_FLAGS) & 1 != 0
    }

    /// Copies the selected categories of `source` into this fresh game memory.
    ///
    /// Call it once on memory created from the kernel's initial data, before
    /// the first field loads. Inventory stacks saturate at 99 units. Character
    /// values become [`CarriedCharacter`] entries; existing entries are
    /// replaced. Returns the count of materia that did not fit into the stock.
    pub fn carry_over_from(&mut self, source: &FF7Memory, selection: &CarryOverSelection) -> usize {
        let carried: Vec<&CharacterRecord> = PERMANENT_MEMBERS
            .iter()
            .chain(OPTIONAL_MEMBERS.iter())
            .filter(|character| {
                PERMANENT_MEMBERS.contains(character) || source.is_character_available(character)
            })
            .filter_map(|character| {
                source
                    .character_record(character)
                    .filter(|record| record.character_id == *character)
            })
            .collect();

        for slot in source.iter_items().filter(|slot| !slot.is_empty()) {
            let Some(item) = ItemId::new(slot.item_id) else {
                continue;
            };
            let selected = match EquipmentId::from_inventory_item(&item).map(|id| id.category()) {
                Some(EquipmentCategory::Weapon | EquipmentCategory::Armor) => selection.equipment,
                Some(EquipmentCategory::Accessory) => selection.accessories,
                None => selection.items && item.raw() <= LAST_REGULAR_ITEM,
            };
            if selected {
                self.add_item(item.raw(), slot.item_count);
            }
        }
        // Extended equipment follows the same selection as kernel equipment.
        for (id, count) in source.extended_equipment() {
            let selected = match id.category() {
                EquipmentCategory::Weapon | EquipmentCategory::Armor => selection.equipment,
                EquipmentCategory::Accessory => selection.accessories,
            };
            if selected {
                self.add_equipment_items(&id, count);
            }
        }
        for record in &carried {
            if selection.equipment {
                self.add_equipment(&EquipmentId::weapon(&record.weapon));
                self.add_equipment(&EquipmentId::armor(&record.armor));
            }
            if let (true, Some(accessory)) = (selection.accessories, &record.accessory) {
                self.add_equipment(&EquipmentId::accessory(accessory));
            }
        }

        let mut dropped = 0;
        if selection.materia {
            let equipped = carried
                .iter()
                .flat_map(|record| record.materia_weapon.iter().chain(&record.materia_armor));
            for materia in source.iter_party_materia().chain(equipped).flatten() {
                if !self.add_materia(materia.clone()) {
                    dropped += 1;
                }
            }
        }
        if selection.gil {
            self.savemap.gil = source.savemap.gil;
        }

        self.extension.carried_characters =
            if selection.levels || selection.sources || selection.limits {
                carried
                    .into_iter()
                    .map(|record| CarriedCharacter {
                        character: record.character_id,
                        record: record.clone(),
                        levels: selection.levels,
                        sources: selection.sources,
                        limits: selection.limits,
                    })
                    .collect()
            } else {
                Vec::new()
            };
        dropped
    }

    /// Returns the carried values that wait for `character` to join.
    pub fn carried_character(&self, character: &CharacterId) -> Option<&CarriedCharacter> {
        self.extension
            .carried_characters
            .iter()
            .find(|carried| carried.character == *character)
    }

    /// Removes the carried values of `character` after the host applied them.
    pub fn remove_carried_character(&mut self, character: &CharacterId) {
        self.extension
            .carried_characters
            .retain(|carried| carried.character != *character);
    }
}

/// Serializes a character record of the save extension through its savemap representation.
pub(crate) fn serialize_record<S: Serializer>(
    record: &CharacterRecord,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    record
        .to_savemap_bytes()
        .map_err(S::Error::custom)?
        .as_slice()
        .serialize(serializer)
}

/// Rejects character records of the save extension unless they decode from a full savemap record.
pub(crate) fn deserialize_record<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<CharacterRecord, D::Error> {
    let bytes = Vec::<u8>::deserialize(deserializer)?;
    let bytes: [u8; SAVEMAP_CHARACTER_RECORD_SIZE] =
        bytes.try_into().map_err(|bytes: Vec<u8>| {
            D::Error::custom(format!(
                "carried record has {} bytes instead of {SAVEMAP_CHARACTER_RECORD_SIZE}",
                bytes.len()
            ))
        })?;
    CharacterRecord::from_savemap_bytes(&bytes).map_err(D::Error::custom)
}
