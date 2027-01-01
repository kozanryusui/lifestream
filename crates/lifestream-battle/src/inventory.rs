//! Owns item stock, reservations and pending Enemy Skill rewards during battle.
//!
//! Preparation snapshots persistent inventory. Accepted commands remove available
//! units and own reservation tokens. Cancellation returns tokens; item preparation
//! consumes them. The battle root retains stock until outcome persistence.
//!
//! # W-Item
//!
//! The first W-Item pick takes its unit out of its slot at once, so the slot can
//! empty before the second pick. Cancelling the second pick's recipient
//! selection gives a unit to the first pick's slot: back to the first item when
//! the slot is empty, otherwise to the item that now fills it. The menu keeps
//! the first pick, so cancel and confirm repeat the gift: this is the original's
//! W-Item duplication.

use bevy::prelude::*;
use lifestream_formats::{ItemId, ItemInventorySlot};
use lifestream_state::catalog::ExtItemId;
use lifestream_state::FF7Memory;

/// Retains inventory positions and quantities for the accepted battle.
#[derive(Component)]
pub(crate) struct BattleInventory {
    /// Checks taken this battle, shared by all copies of the same enemy.
    pub credited_checks: Vec<ExtItemId>,
    /// Enemy attack IDs that grant a reward on victory, in first contact order.
    pub skill_checks: Vec<u16>,
    /// Entry-time persistent item slots guarding the final inventory writeback.
    pub initial: Vec<ItemInventorySlot>,
    /// Persistent inventory positions retained through battle, in slot order.
    pub slots: Vec<InventoryEntry>,
}

/// Retains available and reserved units of an item stack.
pub(crate) struct InventoryEntry {
    /// Persistent item identity, absent when both quantities are zero.
    pub item: Option<ItemId>,
    /// Units available for command selection, from zero through 99.
    pub available: u8,
    /// Units owned by accepted commands.
    ///
    /// Available plus reserved exceeds 99 only after a W-Item gift.
    pub reserved: u8,
}

/// Owns an item unit removed from available stock until consumption or cancellation.
///
/// Command owners must pass this token to [`BattleInventory::consume`] or
/// [`BattleInventory::release`] before outcome persistence. Tokens belong to the
/// inventory that issues them.
#[derive(Debug)]
pub(crate) struct ItemReservation {
    /// Inventory position retained while the reserved unit is outstanding;
    /// absent for a first W-Item pick, whose unit the menu already took.
    slot: Option<usize>,
    /// Item identity of the unit.
    item: ItemId,
}

/// Reports why inventory cannot reserve a requested item.
#[derive(Debug)]
pub(crate) enum ReservationFailure {
    /// Available inventory has no unit with the requested identity.
    Unavailable,
}

impl BattleInventory {
    /// Snapshots persistent inventory while preserving physical slot positions.
    pub fn prepare(memory: &FF7Memory) -> Self {
        let initial: Vec<_> = memory
            .iter_items()
            .map(|slot| slot.to_inventory_slot())
            .collect();
        Self {
            credited_checks: Vec::new(),
            skill_checks: Vec::new(),
            slots: initial
                .iter()
                .map(|slot| match slot {
                    ItemInventorySlot::Empty => InventoryEntry {
                        item: None,
                        available: 0,
                        reserved: 0,
                    },
                    ItemInventorySlot::Occupied(stack) => InventoryEntry {
                        item: Some(stack.item_id.clone()),
                        available: stack.quantity,
                        reserved: 0,
                    },
                })
                .collect(),
            initial,
        }
    }

    /// Removes an available unit and transfers its ownership to the command.
    pub fn reserve(&mut self, item: &ItemId) -> Result<ItemReservation, ReservationFailure> {
        let Some((slot, entry)) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, entry)| entry.item.as_ref() == Some(item) && entry.available > 0)
        else {
            return Err(ReservationFailure::Unavailable);
        };
        // The occupied slot stays assigned while a command can still return its unit.
        entry.available -= 1;
        entry.reserved = entry.reserved.saturating_add(1);
        Ok(ItemReservation {
            slot: Some(slot),
            item: item.clone(),
        })
    }

    /// Returns the reservation of a unit that the first W-Item pick already took.
    pub fn taken(item: &ItemId) -> ItemReservation {
        ItemReservation {
            slot: None,
            item: item.clone(),
        }
    }

    /// Takes an available unit out of `slot` for the first W-Item pick.
    ///
    /// The slot empties when its last unit leaves and no command owns one.
    /// Returns `false` and changes nothing when the slot has no available unit.
    pub fn take(&mut self, slot: usize) -> bool {
        let Some(entry) = self.slots.get_mut(slot).filter(|entry| entry.available > 0) else {
            return false;
        };
        entry.available -= 1;
        if entry.available == 0 && entry.reserved == 0 {
            entry.item = None;
        }
        true
    }

    /// Gives a unit to `slot` when the second W-Item pick's recipient selection cancels.
    ///
    /// An empty slot receives `item`; an occupied slot keeps its item, which can
    /// differ from `item` after Morph filled the slot. The count stops at 99.
    pub fn gift(&mut self, slot: usize, item: &ItemId) {
        let Some(entry) = self.slots.get_mut(slot) else {
            return;
        };
        if entry.item.is_none() {
            entry.item = Some(item.clone());
        }
        entry.available = entry.available.saturating_add(1).min(99);
    }

    /// Returns an unconsumed command unit to available stock.
    ///
    /// A taken W-Item unit has no slot and returns like a new unit through
    /// [`BattleInventory::add`]. What the original does with it is not established.
    pub fn release(&mut self, reservation: ItemReservation) {
        let Some(slot) = reservation.slot else {
            // A full stack or inventory drops the unit; add reports it and changes nothing.
            self.add(&reservation.item);
            return;
        };
        if let Some(entry) = self.slots.get_mut(slot) {
            if entry.reserved > 0 {
                entry.reserved -= 1;
                entry.available = entry.available.saturating_add(1);
            }
        }
    }

    /// Adds a unit to the item's stack, or to the first empty position when it has none.
    ///
    /// Stacks hold at most 99 units. Returns `false` when the stack is full or no
    /// position is free, leaving stock unchanged.
    pub fn add(&mut self, item: &ItemId) -> bool {
        let index = self
            .slots
            .iter()
            .position(|entry| entry.item.as_ref() == Some(item))
            .or_else(|| self.slots.iter().position(|entry| entry.item.is_none()));
        let Some(entry) = index.and_then(|index| self.slots.get_mut(index)) else {
            return false;
        };
        if u16::from(entry.available) + u16::from(entry.reserved) >= 99 {
            return false;
        }
        entry.item = Some(item.clone());
        entry.available += 1;
        true
    }

    /// Consumes a command unit when item preparation starts.
    pub fn consume(&mut self, reservation: ItemReservation) {
        let Some(slot) = reservation.slot else {
            return;
        };
        if let Some(entry) = self.slots.get_mut(slot) {
            if entry.reserved > 0 {
                entry.reserved -= 1;
                if entry.available == 0 && entry.reserved == 0 {
                    entry.item = None;
                }
            }
        }
    }
}
