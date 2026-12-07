//! Cross-character materia transfers live here.

use super::{
    equipment::row_mut,
    types::{
        CharacterMateriaRow, CharacterMateriaSlot, EquipmentMateriaRow, EquipmentMateriaSlot,
        MateriaSocketIndex,
    },
};
use crate::{EquipmentMateriaCapacity, FF7Memory, MateriaInstance};
use lifestream_formats::CharacterId;

impl FF7Memory {
    /// Swaps materia between two character equipment positions.
    pub fn swap_character_materia_slots(
        &mut self,
        source: &CharacterMateriaSlot,
        source_capacity: &EquipmentMateriaCapacity,
        destination: &CharacterMateriaSlot,
        destination_capacity: &EquipmentMateriaCapacity,
    ) -> bool {
        if self.is_materia_locked()
            || source == destination
            || !source_capacity.retains(source.slot.index.index())
            || !destination_capacity.retains(destination.slot.index.index())
            || self.character_record(&source.character).is_none()
            || self.character_record(&destination.character).is_none()
        {
            return false;
        }
        let source_value = self.take_character_materia(source);
        let destination_value = self.take_character_materia(destination);
        self.put_character_materia(source, destination_value);
        self.put_character_materia(destination, source_value);
        true
    }

    /// Swaps positions present in both selected character equipment rows.
    pub fn exchange_compatible_materia_rows(
        &mut self,
        source: &CharacterMateriaRow,
        source_capacity: &EquipmentMateriaCapacity,
        destination: &CharacterMateriaRow,
        destination_capacity: &EquipmentMateriaCapacity,
    ) -> bool {
        if self.is_materia_locked() || source == destination {
            return false;
        }
        let mut changed = false;
        for index in 0..8 {
            if !source_capacity.retains(index) || !destination_capacity.retains(index) {
                continue;
            }
            let Some(socket) = MateriaSocketIndex::new(index) else {
                continue;
            };
            changed |= self.swap_character_materia_slots(
                &CharacterMateriaSlot {
                    character: source.character,
                    slot: EquipmentMateriaSlot {
                        row: source.row,
                        index: socket,
                    },
                },
                source_capacity,
                &CharacterMateriaSlot {
                    character: destination.character,
                    slot: EquipmentMateriaSlot {
                        row: destination.row,
                        index: socket,
                    },
                },
                destination_capacity,
            );
        }
        changed
    }

    /// Exchanges compatible weapon and armor positions between two characters.
    pub fn exchange_compatible_materia_loadouts(
        &mut self,
        source: &CharacterId,
        source_weapon: &EquipmentMateriaCapacity,
        source_armor: &EquipmentMateriaCapacity,
        destination: &CharacterId,
        destination_weapon: &EquipmentMateriaCapacity,
        destination_armor: &EquipmentMateriaCapacity,
    ) -> bool {
        if self.is_materia_locked() || source == destination {
            return false;
        }
        let weapon = self.exchange_compatible_materia_rows(
            &CharacterMateriaRow {
                character: *source,
                row: EquipmentMateriaRow::Weapon,
            },
            source_weapon,
            &CharacterMateriaRow {
                character: *destination,
                row: EquipmentMateriaRow::Weapon,
            },
            destination_weapon,
        );
        let armor = self.exchange_compatible_materia_rows(
            &CharacterMateriaRow {
                character: *source,
                row: EquipmentMateriaRow::Armor,
            },
            source_armor,
            &CharacterMateriaRow {
                character: *destination,
                row: EquipmentMateriaRow::Armor,
            },
            destination_armor,
        );
        weapon || armor
    }

    /// Removes materia from a character equipment position.
    fn take_character_materia(&mut self, slot: &CharacterMateriaSlot) -> Option<MateriaInstance> {
        row_mut(self.character_record_mut(&slot.character)?, &slot.slot.row)
            .get_mut(slot.slot.index.index())?
            .take()
    }

    /// Writes materia to a character equipment position.
    fn put_character_materia(
        &mut self,
        slot: &CharacterMateriaSlot,
        value: Option<MateriaInstance>,
    ) {
        let Some(record) = self.character_record_mut(&slot.character) else {
            return;
        };
        if let Some(target) = row_mut(record, &slot.slot.row).get_mut(slot.slot.index.index()) {
            *target = value;
        }
    }
}
