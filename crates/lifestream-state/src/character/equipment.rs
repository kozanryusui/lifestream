//! Equipment identities and savemap transactions live here.
//!
//! [`FF7Memory`] validates category-specific inventory candidates before
//! changing equipped records. Weapon and armor transactions eject materia from
//! unavailable positions, preserve materia progression, exchange inventory objects, and
//! leave derived-value calculation to the engine catalog owner.
//! Confirming identical equipment preserves inventory and materia. Exchanges
//! consume the candidate before returning equipment so its emptied slot is available.

use crate::character::equipment_types::{CharacterDerivedVitals, EquipmentMateriaCapacity};
use crate::character::RecordSlot;
use crate::MateriaInstance;
use crate::{ActivePartySlot, EquipmentId, FF7Memory, PartyMutationResult};
use lifestream_formats::{AccessoryId, ArmorId, CharacterId, Equipped, WeaponId};

impl FF7Memory {
    /// Returns whether flashback policy blocks equipment changes.
    pub fn is_equipment_locked(&self) -> bool {
        self.flashback_restriction_active()
    }

    /// Equips an inventory weapon and ejects materia from unavailable positions.
    ///
    /// Returns `false` without changes when equipment is locked, the party slot
    /// is empty, or the weapon is absent from inventory.
    pub fn equip_weapon(
        &mut self,
        party_slot: &ActivePartySlot,
        weapon: &Equipped<WeaponId>,
        capacity: &EquipmentMateriaCapacity,
    ) -> bool {
        let candidate = EquipmentId::weapon(weapon);
        if !self.equipment_mutation_allowed(party_slot, &candidate) {
            return false;
        }
        let Some(record_slot) = self.active_party_record_slot(party_slot) else {
            return false;
        };
        let (old, ejected) = {
            let Some(record) = self.record_at_mut(record_slot) else {
                return false;
            };
            let old = record.weapon.clone();
            if old == *weapon {
                return true;
            }
            record.weapon = weapon.clone();
            let ejected = take_unretained_materia(&mut record.materia_weapon, capacity);
            (old, ejected)
        };
        for materia in ejected {
            self.add_or_replace_materia(materia);
        }
        self.remove_equipment(&candidate);
        self.add_equipment(&EquipmentId::weapon(&old));
        true
    }

    /// Equips an inventory armor and ejects materia from unavailable positions.
    ///
    /// Returns `false` without changes when equipment is locked, the party slot
    /// is empty, or the armor is absent from inventory.
    pub fn equip_armor(
        &mut self,
        party_slot: &ActivePartySlot,
        armor: &Equipped<ArmorId>,
        capacity: &EquipmentMateriaCapacity,
    ) -> bool {
        let candidate = EquipmentId::armor(armor);
        if !self.equipment_mutation_allowed(party_slot, &candidate) {
            return false;
        }
        let Some(record_slot) = self.active_party_record_slot(party_slot) else {
            return false;
        };
        let (old, ejected) = {
            let Some(record) = self.record_at_mut(record_slot) else {
                return false;
            };
            let old = record.armor.clone();
            if old == *armor {
                return true;
            }
            record.armor = armor.clone();
            let ejected = take_unretained_materia(&mut record.materia_armor, capacity);
            (old, ejected)
        };
        for materia in ejected {
            self.add_or_replace_materia(materia);
        }
        self.remove_equipment(&candidate);
        self.add_equipment(&EquipmentId::armor(&old));
        true
    }

    /// Equips an inventory accessory without changing equipped materia.
    ///
    /// Returns `false` without changes when equipment is locked, the party slot
    /// is empty, or the accessory is absent from inventory.
    pub fn equip_accessory(
        &mut self,
        party_slot: &ActivePartySlot,
        accessory: &Equipped<AccessoryId>,
    ) -> bool {
        let candidate = EquipmentId::accessory(accessory);
        if !self.equipment_mutation_allowed(party_slot, &candidate) {
            return false;
        }
        let Some(record_slot) = self.active_party_record_slot(party_slot) else {
            return false;
        };
        let old = {
            let Some(record) = self.record_at_mut(record_slot) else {
                return false;
            };
            let old = record.accessory.clone();
            if old.as_ref() == Some(accessory) {
                return true;
            }
            record.accessory = Some(accessory.clone());
            old
        };
        self.remove_equipment(&candidate);
        if let Some(old) = old {
            self.add_equipment(&EquipmentId::accessory(&old));
        }
        true
    }

    /// Clears the selected character's accessory and returns it to inventory.
    ///
    /// Returns `false` when equipment is locked or the party slot is empty. A
    /// valid party slot succeeds when no accessory is equipped.
    pub fn remove_accessory(&mut self, party_slot: &ActivePartySlot) -> bool {
        if self.is_equipment_locked() {
            return false;
        }
        let Some(record_slot) = self.active_party_record_slot(party_slot) else {
            return false;
        };
        let old = {
            let Some(record) = self.record_at_mut(record_slot) else {
                return false;
            };
            record.accessory.take()
        };
        if let Some(old) = old {
            self.add_equipment(&EquipmentId::accessory(&old));
        }
        true
    }

    /// Returns a character's materia and accessory to party inventory.
    ///
    /// Field scripts use this when a character leaves the party. Weapon
    /// materia moves to the stock first, then armor materia, each in socket
    /// order. Materia that finds no empty stock position is lost. Weapon and
    /// armor stay equipped. The equipment lock does not apply. Returns `false`
    /// when the character has no character record. The caller refreshes
    /// catalog-derived HP/MP maxima afterward.
    pub fn return_character_materia_and_accessory(&mut self, character: &CharacterId) -> bool {
        let Some(record) = self.character_record_mut(character) else {
            return false;
        };
        let materia: Vec<MateriaInstance> = record
            .materia_weapon
            .iter_mut()
            .chain(record.materia_armor.iter_mut())
            .filter_map(Option::take)
            .collect();
        let accessory = record.accessory.take();
        for materia in materia {
            self.add_materia(materia);
        }
        if let Some(accessory) = accessory {
            self.add_equipment(&EquipmentId::accessory(&accessory));
        }
        true
    }

    /// Applies recalculated maxima to a playable character record.
    pub fn apply_character_derived_vitals_for_character(
        &mut self,
        character: &lifestream_formats::CharacterId,
        vitals: &CharacterDerivedVitals,
    ) -> PartyMutationResult {
        let Some(record_slot) = self.record_slot(character) else {
            return PartyMutationResult::EmptySlot;
        };
        let Some(record) = self.record_at_mut(record_slot) else {
            return PartyMutationResult::EmptySlot;
        };
        record.hp_max = vitals.maximum_hp.max(10);
        record.mp_max = vitals.maximum_mp.max(10);
        record.hp_current = record.hp_current.min(record.hp_max);
        record.mp_current = record.mp_current.min(record.mp_max);
        PartyMutationResult::Applied
    }

    /// Returns the record storage of an occupied active-party slot.
    fn active_party_record_slot(&self, party_slot: &ActivePartySlot) -> Option<RecordSlot> {
        let members = self.savemap.party_slots;
        self.record_slot(members.get(party_slot.index())?)
    }

    /// Returns whether an equipment transaction may change memory.
    fn equipment_mutation_allowed(
        &self,
        party_slot: &ActivePartySlot,
        candidate: &EquipmentId,
    ) -> bool {
        !self.is_equipment_locked()
            && self.active_party_record_slot(party_slot).is_some()
            && self.equipment_count(candidate) != 0
    }
}

/// Removes equipped materia from positions absent in the replacement equipment.
fn take_unretained_materia(
    slots: &mut [Option<MateriaInstance>; 8],
    capacity: &EquipmentMateriaCapacity,
) -> Vec<MateriaInstance> {
    slots
        .iter_mut()
        .enumerate()
        .filter_map(|(index, slot)| {
            if capacity.retains(index) {
                return None;
            }
            slot.take()
        })
        .collect()
}
