//! Item inventory accessors live here.
//!
//! [`FF7Memory`] exposes item operations while [`lifestream_formats::Savemap`] owns the
//! inventory and applies stack mutation rules.

use crate::inventory::item_storage::ItemStorage;
use crate::FF7Memory;
use lifestream_formats::{ItemId, ItemInventorySlot, ItemSlot, ITEM_SLOT_COUNT};

/// Identifies a validated position in persistent item inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemSlotIndex(
    /// Zero-based item-table position, always below [`ITEM_SLOT_COUNT`].
    usize,
);

impl ItemSlotIndex {
    /// Validates a zero-based position in the fixed item table.
    pub fn new(index: usize) -> Option<Self> {
        (index < ITEM_SLOT_COUNT).then_some(Self(index))
    }

    /// Returns the zero-based inventory position retained across a transaction.
    pub fn index(&self) -> usize {
        self.0
    }
}

impl FF7Memory {
    /// Iterates over all savemap item slots.
    pub fn iter_items(&self) -> impl Iterator<Item = &ItemSlot> {
        self.savemap.iter_items()
    }

    /// Decodes the packed item at a validated inventory position.
    pub fn item_inventory_slot(&self, index: &ItemSlotIndex) -> ItemInventorySlot {
        self.savemap.item_inventory_slot(index)
    }

    /// Replaces a validated inventory position, capping its quantity at the stack limit.
    pub fn set_item_inventory_slot(&mut self, index: &ItemSlotIndex, slot: ItemInventorySlot) {
        self.savemap.set_item_inventory_slot(index, slot);
    }

    /// Returns the first matching stack count for `item_id`.
    ///
    /// Field `CKITM` uses this path. The returned count uses item units and
    /// returns `0` when no non-empty slot stores the masked item id.
    pub fn item_count(&self, item_id: u16) -> u8 {
        self.savemap.item_count(item_id)
    }

    /// Adds `quantity` items to party inventory.
    ///
    /// Field `STITM` uses this path. The item id is masked to `0x01FF`;
    /// quantities saturate at [`lifestream_formats::ITEM_STACK_LIMIT`] item units in the
    /// first matching stack, or in the first empty slot when no stack exists.
    pub fn add_item(&mut self, item_id: u16, quantity: u8) {
        self.savemap.add_item(item_id, quantity);
    }

    /// Adds a typed item stack when party inventory has sufficient capacity.
    ///
    /// Returns `false` without mutation when `quantity` is zero or exceeds
    /// [`lifestream_formats::ITEM_STACK_LIMIT`], a matching stack would exceed that limit,
    /// or no empty slot exists.
    pub fn try_add_item_stack(&mut self, item_id: &ItemId, quantity: u8) -> bool {
        self.savemap.try_add_item_stack(item_id, quantity)
    }

    /// Removes `quantity` items from party inventory.
    ///
    /// Field `DLITM` uses this path. Removal affects the first matching
    /// non-empty slot and returns the removed item-unit count.
    pub fn remove_item(&mut self, item_id: u16, quantity: u8) -> u8 {
        self.savemap.remove_item(item_id, quantity)
    }

    /// Fills savemap item slots through the field inventory helper rule.
    ///
    /// Field `FLITM` uses this path. It attempts to add
    /// [`lifestream_formats::ITEM_STACK_LIMIT`] item units for each raw item id in
    /// `0x000..=0x1FF`, stopping implicitly when the 320-slot table is full.
    pub fn fill_all_items(&mut self) {
        self.savemap.fill_all_items();
    }

    /// Clears every savemap item slot to the packed `0xFFFF` empty marker.
    ///
    /// Field `CLITM` uses this path.
    pub fn clear_items(&mut self) {
        self.savemap.clear_items();
    }
}
