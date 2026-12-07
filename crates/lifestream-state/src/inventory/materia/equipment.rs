//! Equipped materia access and transactions live here.
//!
//! This module validates equipment capacity before moving materia between
//! character records and party stock.

use super::types::{CharacterMateriaSlot, EquipmentMateriaRow, MateriaStockIndex};
use crate::{EquipmentMateriaCapacity, FF7Memory, MateriaInstance};
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, CharacterId};

impl FF7Memory {
    /// Returns materia installed at a typed character equipment position.
    pub fn character_materia(&self, slot: &CharacterMateriaSlot) -> Option<&MateriaInstance> {
        let record = self.character_record(&slot.character)?;
        row(record, &slot.slot.row)
            .get(slot.slot.index.index())?
            .as_ref()
    }

    /// Swaps a character equipment position with a stock position.
    pub fn swap_character_materia_with_stock(
        &mut self,
        slot: &CharacterMateriaSlot,
        capacity: &EquipmentMateriaCapacity,
        stock: &MateriaStockIndex,
    ) -> bool {
        if self.is_materia_locked() || !capacity.retains(slot.slot.index.index()) {
            return false;
        }
        let Some(record_slot) = self.record_slot(&slot.character) else {
            return false;
        };
        let stock_value = self.savemap.party_materia[stock.index()].clone();
        let equipped_value = {
            let Some(record) = self.record_at_mut(record_slot) else {
                return false;
            };
            let Some(value) = row_mut(record, &slot.slot.row).get_mut(slot.slot.index.index())
            else {
                return false;
            };
            std::mem::replace(value, stock_value)
        };
        self.savemap.party_materia[stock.index()] = equipped_value;
        true
    }

    /// Returns installed materia to the first empty stock position.
    pub fn remove_equipped_materia_to_stock(
        &mut self,
        slot: &CharacterMateriaSlot,
        capacity: &EquipmentMateriaCapacity,
    ) -> bool {
        if self.is_materia_locked() || !capacity.retains(slot.slot.index.index()) {
            return false;
        }
        let Some(stock) = self.savemap.party_materia.iter().position(Option::is_none) else {
            return false;
        };
        let value = self
            .character_record_mut(&slot.character)
            .and_then(|record| row_mut(record, &slot.slot.row).get_mut(slot.slot.index.index()))
            .and_then(Option::take);
        let Some(value) = value else {
            return false;
        };
        self.savemap.party_materia[stock] = Some(value);
        true
    }

    /// Returns installed materia from a character to empty stock positions.
    pub fn remove_all_equipped_materia(&mut self, character: &CharacterId) -> usize {
        if self.is_materia_locked() {
            return 0;
        }
        let Some(record_slot) = self.record_slot(character) else {
            return 0;
        };
        let mut removed = 0;
        for equipment_row in [EquipmentMateriaRow::Weapon, EquipmentMateriaRow::Armor] {
            for index in 0..8 {
                let Some(stock) = self.savemap.party_materia.iter().position(Option::is_none)
                else {
                    return removed;
                };
                let value = self
                    .record_at_mut(record_slot)
                    .and_then(|record| row_mut(record, &equipment_row).get_mut(index))
                    .and_then(Option::take);
                if let Some(value) = value {
                    self.savemap.party_materia[stock] = Some(value);
                    removed += 1;
                }
            }
        }
        removed
    }
}

/// Borrows a character record's selected equipment materia row.
pub(super) fn row<'a>(
    record: &'a CharacterRecord,
    equipment_row: &EquipmentMateriaRow,
) -> &'a [Option<MateriaInstance>; 8] {
    match equipment_row {
        EquipmentMateriaRow::Weapon => &record.materia_weapon,
        EquipmentMateriaRow::Armor => &record.materia_armor,
    }
}

/// Borrows a mutable character equipment materia row.
pub(super) fn row_mut<'a>(
    record: &'a mut CharacterRecord,
    equipment_row: &EquipmentMateriaRow,
) -> &'a mut [Option<MateriaInstance>; 8] {
    match equipment_row {
        EquipmentMateriaRow::Weapon => &mut record.materia_weapon,
        EquipmentMateriaRow::Armor => &mut record.materia_armor,
    }
}
