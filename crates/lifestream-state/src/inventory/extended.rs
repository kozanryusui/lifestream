//! Inventory of the extended equipment lives here.
//!
//! The native inventory cannot hold extended equipment, so the save extension
//! counts it. Equipment transactions move equipment between character records
//! and this inventory or the native inventory through
//! [`FF7Memory::add_equipment`] and [`FF7Memory::remove_equipment`].

use crate::{EquipmentCategory, EquipmentId, FF7Memory};
use lifestream_formats::{ExtItemId, ITEM_STACK_LIMIT};

use serde::{Deserialize, Serialize};

/// Holds the count of an extended equipment item in the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExtendedStack {
    /// Extended item identity.
    pub(crate) id: ExtItemId,
    /// Equipment family of the item.
    pub(crate) category: EquipmentCategory,
    /// Count in item units, from 1 to [`ITEM_STACK_LIMIT`].
    pub(crate) count: u8,
}

impl FF7Memory {
    /// Iterates the extended equipment of the inventory with its counts, in
    /// the order it entered the inventory.
    pub fn extended_equipment(&self) -> impl Iterator<Item = (EquipmentId, u8)> + '_ {
        self.extension.extended_items.iter().map(|stack| {
            (
                EquipmentId::Extended {
                    category: stack.category,
                    id: stack.id,
                },
                stack.count,
            )
        })
    }

    /// Returns how many of an equipment item the native or the extended
    /// inventory holds.
    pub fn equipment_count(&self, id: &EquipmentId) -> u8 {
        match (id, id.inventory_item()) {
            (EquipmentId::Extended { id, .. }, _) => self
                .extension
                .extended_items
                .iter()
                .find(|stack| stack.id == *id)
                .map_or(0, |stack| stack.count),
            (_, Some(item)) => self.item_count(item.raw()),
            (_, None) => 0,
        }
    }

    /// Adds `count` equipment items to the native or the extended inventory;
    /// counts saturate at [`ITEM_STACK_LIMIT`].
    pub fn add_equipment_items(&mut self, id: &EquipmentId, count: u8) {
        match (id, id.inventory_item()) {
            (EquipmentId::Extended { category, id }, _) => {
                let stacks = &mut self.extension.extended_items;
                match stacks.iter_mut().find(|stack| stack.id == *id) {
                    Some(stack) => {
                        stack.count = stack.count.saturating_add(count).min(ITEM_STACK_LIMIT)
                    }
                    None if count > 0 => stacks.push(ExtendedStack {
                        id: *id,
                        category: *category,
                        count: count.min(ITEM_STACK_LIMIT),
                    }),
                    None => {}
                }
            }
            (_, Some(item)) => self.add_item(item.raw(), count),
            (_, None) => {}
        }
    }

    /// Puts an equipment item into the native or the extended inventory.
    pub(crate) fn add_equipment(&mut self, id: &EquipmentId) {
        self.add_equipment_items(id, 1);
    }

    /// Takes an equipment item out of the native or the extended inventory.
    pub(crate) fn remove_equipment(&mut self, id: &EquipmentId) {
        match (id, id.inventory_item()) {
            (EquipmentId::Extended { id, .. }, _) => {
                let stacks = &mut self.extension.extended_items;
                if let Some(position) = stacks.iter().position(|stack| stack.id == *id) {
                    stacks[position].count = stacks[position].count.saturating_sub(1);
                    if stacks[position].count == 0 {
                        stacks.remove(position);
                    }
                }
            }
            (_, Some(item)) => {
                self.remove_item(item.raw(), 1);
            }
            (_, None) => {}
        }
    }
}
