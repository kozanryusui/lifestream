//! Item menu context reads and inventory arrangement live here.
//!
//! Script banks own key-item flags and Save Crystal requests. Inventory
//! operations preserve packed stacks, including empty positions.

use crate::catalog::ExtItemId;
use crate::{BankId, FF7Memory, ItemSlotIndex};
use lifestream_formats::{ItemId, ItemInventorySlot, KeyItemId, ITEM_SLOT_COUNT};

/// Identifies an entry of the key item menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyItemEntry {
    /// An owned key item by its bit, 0 to 63.
    KeyItem(u8),
    /// An extension item of [`SaveExtension::listed_key_items`](crate::SaveExtension::listed_key_items).
    Extension(ExtItemId),
}

impl FF7Memory {
    /// Returns the entries of the key item menu: the owned key items in id
    /// order, then the listed extension items.
    pub fn key_item_entries(&self) -> Vec<KeyItemEntry> {
        self.key_items()
            .map(KeyItemEntry::KeyItem)
            .chain(
                self.extension
                    .listed_key_items
                    .iter()
                    .copied()
                    .map(KeyItemEntry::Extension),
            )
            .collect()
    }

    /// Iterates owned key-item identifiers in ascending order within the 64-bit collection.
    pub fn key_items(&self) -> impl Iterator<Item = u8> + '_ {
        (0_u8..64).filter(|id| self.read_u8(&BankId::Bank1U8, 0x40 + id / 8) & (1 << (id % 8)) != 0)
    }

    /// Sets or clears the ownership bit of a key item.
    pub fn set_key_item(&mut self, id: &KeyItemId, owned: bool) {
        let address = 0x40 + id.raw() / 8;
        let mask = 1 << (id.raw() % 8);
        let flags = self.read_u8(&BankId::Bank1U8, address);
        let flags = if owned { flags | mask } else { flags & !mask };
        self.write_u8(&BankId::Bank1U8, address, flags);
    }

    /// Returns whether the current field permits requesting a Save Crystal.
    pub fn can_use_save_crystal(&self) -> bool {
        self.read_u8(&BankId::Bank4U8, 0x60) & 2 != 0
    }

    /// Requests field confirmation without consuming the selected Save Crystal.
    /// Field scripts consume the item after confirmation and clear the request.
    pub fn request_save_crystal(&mut self, slot: &ItemSlotIndex, expected: &ItemId) -> bool {
        if expected.raw() != 0x62 || !self.can_use_save_crystal() {
            return false;
        }
        if !matches!(self.item_inventory_slot(slot), ItemInventorySlot::Occupied(stack)
            if stack.item_id == *expected && stack.quantity > 0)
        {
            return false;
        }
        let flags = self.read_u8(&BankId::Bank4U8, 0x60);
        self.write_u8(&BankId::Bank4U8, 0x60, flags | 1);
        true
    }

    /// Returns whether the Save command's disabled bit permits resting with a Tent.
    pub fn can_use_tent(&self) -> bool {
        self.read_u16(&BankId::Bank1U16, 0x1e) & 0x200 == 0
    }

    /// Exchanges packed inventory positions without merging or changing stack quantities.
    pub fn swap_items(&mut self, source: &ItemSlotIndex, destination: &ItemSlotIndex) {
        self.savemap
            .party_items
            .swap(source.index(), destination.index());
    }

    /// Reorders all inventory positions from a permutation of their current indices.
    /// Missing or repeated positions reject the operation without mutation.
    pub fn arrange_items(&mut self, order: &[ItemSlotIndex]) -> bool {
        if order.len() != ITEM_SLOT_COUNT {
            return false;
        }
        let mut seen = [false; ITEM_SLOT_COUNT];
        let mut arranged = self.savemap.party_items;
        for (destination, source) in arranged.iter_mut().zip(order) {
            let Some(used) = seen.get_mut(source.index()) else {
                return false;
            };
            if *used {
                return false;
            }
            *used = true;
            let Some(item) = self.savemap.party_items.get(source.index()) else {
                return false;
            };
            *destination = *item;
        }
        self.savemap.party_items = arranged;
        true
    }
}
