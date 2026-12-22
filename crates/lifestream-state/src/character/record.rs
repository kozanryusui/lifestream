//! Character-record lookup and PHS policy live here.
//!
//! Playable identities and flashback aliases resolve to character records. Availability mutations
//! clear field slots when a character becomes unavailable. Menu membership
//! changes only at an explicit party synchronization boundary.
//!
//! The savemap holds nine records. Sephiroth shares record 7 with Vincent as
//! the flashback guest; as a playable character of a randomizer game, his
//! record is in the save extension, and [`FF7Memory::record_slot`] selects it.

use crate::persistence::extension::GuestRecord;
use crate::FF7Memory;
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, AccessoryId, ArmorId, CharacterId, Equipped,
    LimitAttackSlot, LimitLevel, MateriaInstance, WeaponId,
};
use serde::{Deserialize, Serialize};

/// Holds the equipment and the equipped materia that a character starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartingEquipment {
    /// Weapon.
    pub weapon: Equipped<WeaponId>,
    /// Armor.
    pub armor: Equipped<ArmorId>,
    /// Accessory; `None` leaves the slot empty.
    pub accessory: Option<Equipped<AccessoryId>>,
    /// Materia in the weapon slots, by slot position.
    pub materia_weapon: [Option<MateriaInstance>; 8],
    /// Materia in the armor slots, by slot position.
    pub materia_armor: [Option<MateriaInstance>; 8],
}

/// Identifies the storage of a character record.
///
/// Two identities that resolve to the same slot share a record, such as
/// Young Cloud and Cait Sith.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RecordSlot {
    /// Savemap record by index in `0..9`.
    Savemap(usize),
    /// Record of the playable Sephiroth in the save extension.
    Sephiroth,
}

/// Returns the savemap record index for a playable character identity.
///
/// Sephiroth's index is the flashback guest record; [`FF7Memory::record_slot`]
/// selects his playable record instead when it exists.
pub(crate) fn record_index(character: &CharacterId) -> Option<usize> {
    match character {
        CharacterId::Cloud
        | CharacterId::Barret
        | CharacterId::Tifa
        | CharacterId::Aeris
        | CharacterId::RedXIII
        | CharacterId::Yuffie
        | CharacterId::CaitSith
        | CharacterId::Vincent
        | CharacterId::Cid => Some(usize::from(character.to_raw())),
        CharacterId::YoungCloud => Some(6),
        CharacterId::Sephiroth => Some(7),
        CharacterId::Chocobo | CharacterId::None | CharacterId::Blocked => None,
    }
}

/// Marks every active party member available for PHS.
pub(crate) fn ensure_active_party_available(memory: &mut FF7Memory) {
    for character in memory.savemap.party_slots {
        memory.config.set_character_available(&character, true);
    }
}

impl FF7Memory {
    /// Returns the storage of a character's record.
    pub(crate) fn record_slot(&self, character: &CharacterId) -> Option<RecordSlot> {
        if *character == CharacterId::Sephiroth && self.extension.sephiroth.is_some() {
            return Some(RecordSlot::Sephiroth);
        }
        record_index(character).map(RecordSlot::Savemap)
    }

    /// Returns the record in a storage slot.
    pub(crate) fn record_at(&self, slot: RecordSlot) -> Option<&CharacterRecord> {
        match slot {
            RecordSlot::Savemap(index) => self.savemap.character_records.get(index),
            RecordSlot::Sephiroth => self.extension.sephiroth.as_ref().map(|guest| &guest.record),
        }
    }

    /// Returns the mutable record in a storage slot.
    pub(crate) fn record_at_mut(&mut self, slot: RecordSlot) -> Option<&mut CharacterRecord> {
        match slot {
            RecordSlot::Savemap(index) => self.savemap.character_records.get_mut(index),
            RecordSlot::Sephiroth => self
                .extension
                .sephiroth
                .as_mut()
                .map(|guest| &mut guest.record),
        }
    }

    /// Returns the mutable record of a character identity.
    pub(crate) fn character_record_mut(
        &mut self,
        character: &CharacterId,
    ) -> Option<&mut CharacterRecord> {
        let slot = self.record_slot(character)?;
        self.record_at_mut(slot)
    }

    /// Reports whether Sephiroth has a playable record, which a randomizer
    /// game creates when he joins.
    ///
    /// Without it, Sephiroth is the flashback guest: kernel party scripts
    /// control him in battle and his spells cost no MP.
    pub fn has_playable_sephiroth(&self) -> bool {
        self.extension.sephiroth.is_some()
    }

    /// Makes `record` the record of the playable Sephiroth.
    ///
    /// The record identity becomes Sephiroth. PHS availability stays
    /// unchanged; the caller makes him available.
    pub fn add_playable_sephiroth(&mut self, mut record: CharacterRecord) {
        record.character_id = CharacterId::Sephiroth;
        self.extension.sephiroth = Some(GuestRecord { record });
    }

    /// Writes up to nine encoded name bytes into a valid character record.
    /// Pads the remaining name with terminators and rejects an invalid record index.
    pub fn rename_character_record(&mut self, index: usize, encoded: &[u8]) -> bool {
        let Some(record) = self.savemap.character_records.get_mut(index) else {
            return false;
        };
        let count = encoded.len().min(9);
        record.name.fill(0xFF);
        record.name[..count].copy_from_slice(&encoded[..count]);
        true
    }

    /// Captures an owned character record without retaining a borrow of memory.
    /// The result preserves saved values and remains unchanged after mutations.
    /// Flashback identities use their temporary character records; other
    /// non-playable identities return [`None`].
    pub fn character_snapshot(&self, character: &CharacterId) -> Option<CharacterRecord> {
        self.character_record(character).cloned()
    }

    /// Returns a character name from a playable savemap record.
    pub fn character_name(&self, character: &CharacterId) -> Option<[u8; 12]> {
        self.character_record(character).map(|record| record.name)
    }

    /// Returns the savemap record for a playable character identity.
    pub fn character_record(&self, character: &CharacterId) -> Option<&CharacterRecord> {
        self.record_at(self.record_slot(character)?)
    }

    /// Learns the Limit attack at a level's position for a playable character.
    ///
    /// Returns `false` when the character has no savemap record.
    pub fn learn_limit(
        &mut self,
        character: &CharacterId,
        level: &LimitLevel,
        slot: &LimitAttackSlot,
    ) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.learn_limit(level, slot);
        true
    }

    /// Forgets every learned Limit attack of a playable character.
    ///
    /// Returns `false` when the character has no savemap record.
    pub fn forget_limits(&mut self, character: &CharacterId) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.forget_limits();
        true
    }

    /// Replaces the equipment and the equipped materia of a playable
    /// character, without inventory changes.
    ///
    /// Start profiles use it for characters that join with set equipment;
    /// the replaced equipment and materia are gone. The caller rebuilds the
    /// derived values. Returns `false` when the character has no savemap
    /// record.
    pub fn set_starting_equipment(
        &mut self,
        character: &CharacterId,
        equipment: StartingEquipment,
    ) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.weapon = equipment.weapon;
        record.armor = equipment.armor;
        record.accessory = equipment.accessory;
        record.materia_weapon = equipment.materia_weapon;
        record.materia_armor = equipment.materia_armor;
        true
    }

    /// Writes `character` as the identity of its record.
    ///
    /// Records 6 and 7 belong to Young Cloud and Sephiroth until Cait Sith and
    /// Vincent join; joining writes the new identity. Returns false for identities
    /// without a playable record.
    pub fn set_record_identity(&mut self, character: &CharacterId) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.character_id = *character;
        true
    }

    /// Raises every playable record to its limits for test saves:
    /// level 99, all six base stats 255, 9999 HP and 999 MP, all current, and
    /// a Ribbon as accessory against status effects such as Mini.
    ///
    /// Experience and stat bonuses stay unchanged. A replaced accessory is
    /// not returned to the inventory.
    pub fn max_character_records(&mut self) {
        // Accessory 0x12 is the Ribbon, item 0x132 = 0x120 + 0x12.
        let ribbon = AccessoryId::new(0x12);
        let guest = self
            .extension
            .sephiroth
            .as_mut()
            .map(|guest| &mut guest.record);
        for record in self.savemap.character_records.iter_mut().chain(guest) {
            if let Some(ribbon) = &ribbon {
                record.accessory = Some(Equipped::Kernel(ribbon.clone()));
            }
            record.level = 99;
            record.strength = 255;
            record.vitality = 255;
            record.magic = 255;
            record.spirit = 255;
            record.dexterity = 255;
            record.luck = 255;
            record.hp_base = 9999;
            record.hp_max = 9999;
            record.hp_current = 9999;
            record.mp_base = 999;
            record.mp_max = 999;
            record.mp_current = 999;
        }
    }

    /// Writes a menu-encoded name into a playable savemap record.
    pub fn set_character_name(&mut self, character: &CharacterId, name: [u8; 12]) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        record.name = name;
        true
    }

    /// Returns whether `character` is selectable in PHS.
    ///
    /// Sephiroth also needs his playable record. The availability bit is in
    /// the native save, while the record is in the save extension, which a
    /// save can lose.
    pub fn is_character_available(&self, character: &CharacterId) -> bool {
        self.config.is_character_available(character)
            && (*character != CharacterId::Sephiroth || self.has_playable_sephiroth())
    }

    /// Iterates PHS-available playable characters.
    ///
    /// PHS locking does not exclude a character from this iterator.
    pub fn available_characters(&self) -> impl Iterator<Item = CharacterId> + '_ {
        [
            CharacterId::Cloud,
            CharacterId::Barret,
            CharacterId::Tifa,
            CharacterId::Aeris,
            CharacterId::RedXIII,
            CharacterId::Yuffie,
            CharacterId::CaitSith,
            CharacterId::Vincent,
            CharacterId::Cid,
            CharacterId::Sephiroth,
        ]
        .into_iter()
        .filter(|character| self.is_character_available(character))
    }

    /// Sets whether `character` is selectable in PHS.
    ///
    /// Disabling a field member clears its slot without moving survivors or
    /// changing menu membership. Player control remains unchanged.
    pub fn set_character_available(&mut self, character: &CharacterId, available: bool) {
        self.config.set_character_available(character, available);
        if available {
            return;
        }
        let seat = self.seat(*character);
        let mut party = self.field_party_members();
        if !party.contains(&seat) {
            return;
        }
        for member in &mut party {
            if *member == seat {
                *member = CharacterId::None;
            }
        }
        self.set_field_party_members(party);
    }

    /// Returns whether `character` is locked in PHS.
    pub fn is_character_locked(&self, character: &CharacterId) -> bool {
        self.config.is_character_locked(character)
    }

    /// Sets whether `character` is locked in PHS.
    pub fn set_character_locked(&mut self, character: &CharacterId, locked: bool) {
        self.config.set_character_locked(character, locked);
    }

    /// Counts matching equipment held by PHS-available character records.
    pub fn equipped_item_count(&self, item_id: u16) -> u32 {
        self.available_characters()
            .filter_map(|character| self.character_record(&character))
            .filter(|record| match item_id {
                0x080..=0x0FF => record
                    .weapon
                    .kernel()
                    .is_some_and(|id| u16::from(id.raw()) + 0x80 == item_id),
                0x100..=0x11F => record
                    .armor
                    .kernel()
                    .is_some_and(|id| u16::from(id.raw()) + 0x100 == item_id),
                0x120..=0x13F => record
                    .accessory
                    .as_ref()
                    .and_then(Equipped::kernel)
                    .is_some_and(|id| u16::from(id.raw()) + 0x120 == item_id),
                _ => false,
            })
            .count() as u32
    }

    /// Counts matching materia held by PHS-available character records.
    pub fn equipped_materia_count(&self, materia_id: u8) -> u32 {
        self.available_characters()
            .filter_map(|character| self.character_record(&character))
            .flat_map(|record| {
                record
                    .materia_weapon
                    .iter()
                    .chain(record.materia_armor.iter())
            })
            .filter_map(Option::as_ref)
            .map(|materia| materia.id())
            .filter(|id| id.raw() == materia_id)
            .count() as u32
    }
}
