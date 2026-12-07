//! Savemap item-table access and mutation live here.
//!
//! [`Savemap`] owns the fixed 320-slot table. This module applies packed item
//! stack rules beneath the public [`crate::FF7Memory`] facade.

use crate::ItemSlotIndex;
use lifestream_formats::{
    ItemId, ItemInventorySlot, ItemSlot, Savemap, ITEM_STACK_LIMIT, PACKED_ITEM_ID_MASK,
};

/// Item table operations on the savemap.
pub(crate) trait ItemStorage {
    /// Iterates all item slots.
    fn iter_items(&self) -> impl Iterator<Item = &ItemSlot>;

    /// Decodes a position validated against the fixed item-table length.
    fn item_inventory_slot(&self, index: &ItemSlotIndex) -> ItemInventorySlot;

    /// Encodes a replacement stack at a validated item-table position.
    fn set_item_inventory_slot(&mut self, index: &ItemSlotIndex, slot: ItemInventorySlot);

    /// Returns the first stored quantity for `item_id`.
    fn item_count(&self, item_id: u16) -> u8;

    /// Adds items to the first matching stack or empty slot.
    fn add_item(&mut self, item_id: u16, quantity: u8);

    /// Adds items only when a matching stack or empty slot can store them.
    fn try_add_item_stack(&mut self, item_id: &ItemId, quantity: u8) -> bool;

    /// Removes items from the first matching stack and returns the removed count.
    fn remove_item(&mut self, item_id: u16, quantity: u8) -> u8;

    /// Fills item slots through the 99-unit insertion rule.
    fn fill_all_items(&mut self);

    /// Clears every item slot to the packed empty marker.
    fn clear_items(&mut self);
}

impl ItemStorage for Savemap {
    /// Iterates all item slots.
    fn iter_items(&self) -> impl Iterator<Item = &ItemSlot> {
        self.party_items.iter()
    }

    /// Decodes a position validated against the fixed item-table length.
    fn item_inventory_slot(&self, index: &ItemSlotIndex) -> ItemInventorySlot {
        self.party_items[index.index()].to_inventory_slot()
    }

    /// Encodes a replacement stack at a validated item-table position.
    fn set_item_inventory_slot(&mut self, index: &ItemSlotIndex, slot: ItemInventorySlot) {
        self.party_items[index.index()] = match slot {
            ItemInventorySlot::Empty => ItemSlot::default(),
            ItemInventorySlot::Occupied(stack) => ItemSlot {
                item_id: stack.item_id.raw(),
                item_count: stack.quantity.min(ITEM_STACK_LIMIT),
            },
        };
    }

    /// Returns the first stored quantity for `item_id`.
    fn item_count(&self, item_id: u16) -> u8 {
        let item_id = item_id & PACKED_ITEM_ID_MASK;
        self.party_items
            .iter()
            .find(|slot| !slot.is_empty() && slot.item_id == item_id)
            .map_or(0, |slot| slot.item_count)
    }

    /// Adds items to the first matching stack or empty slot.
    fn add_item(&mut self, item_id: u16, quantity: u8) {
        if quantity == 0 {
            return;
        }
        let item_id = item_id & PACKED_ITEM_ID_MASK;
        if let Some(slot) = self
            .party_items
            .iter_mut()
            .find(|slot| !slot.is_empty() && slot.item_id == item_id)
        {
            slot.item_count = slot
                .item_count
                .saturating_add(quantity)
                .min(ITEM_STACK_LIMIT);
            return;
        }
        if let Some(slot) = self.party_items.iter_mut().find(|slot| slot.is_empty()) {
            slot.item_id = item_id;
            slot.item_count = quantity.min(ITEM_STACK_LIMIT);
        }
    }

    /// Adds items only when a matching stack or empty slot can store them.
    fn try_add_item_stack(&mut self, item_id: &ItemId, quantity: u8) -> bool {
        if quantity == 0 || quantity > ITEM_STACK_LIMIT {
            return false;
        }
        if let Some(slot) = self
            .party_items
            .iter_mut()
            .find(|slot| !slot.is_empty() && slot.item_id == item_id.raw())
        {
            let Some(quantity) = slot.item_count.checked_add(quantity) else {
                return false;
            };
            if quantity > ITEM_STACK_LIMIT {
                return false;
            }
            slot.item_count = quantity;
            return true;
        }
        let Some(slot) = self.party_items.iter_mut().find(|slot| slot.is_empty()) else {
            return false;
        };
        slot.item_id = item_id.raw();
        slot.item_count = quantity;
        true
    }

    /// Removes items from the first matching stack and returns the removed count.
    fn remove_item(&mut self, item_id: u16, quantity: u8) -> u8 {
        if quantity == 0 {
            return 0;
        }
        let item_id = item_id & PACKED_ITEM_ID_MASK;
        let Some(slot) = self
            .party_items
            .iter_mut()
            .find(|slot| !slot.is_empty() && slot.item_id == item_id)
        else {
            return 0;
        };
        let removed = slot.item_count.min(quantity);
        if removed == slot.item_count {
            *slot = ItemSlot::default();
        } else {
            slot.item_count -= removed;
        }
        removed
    }

    /// Fills item slots through the 99-unit insertion rule.
    fn fill_all_items(&mut self) {
        for item_id in 0..=PACKED_ITEM_ID_MASK {
            self.add_item(item_id, ITEM_STACK_LIMIT);
        }
    }

    /// Clears every item slot to the packed empty marker.
    fn clear_items(&mut self) {
        for slot in &mut self.party_items {
            *slot = ItemSlot::default();
        }
    }
}
