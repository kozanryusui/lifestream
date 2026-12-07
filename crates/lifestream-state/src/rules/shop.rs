//! Shop inventory and gil transactions live here.
//!
//! Functions validate complete transactions before mutating [`FF7Memory`].
//! Item purchase insertion reports capacity failure before gil is removed.
//! Callers receive typed outcomes for sound and UI feedback and never observe
//! partially applied inventory or gil changes.

use crate::catalog::{ItemDefinition, MateriaDefinition};

use crate::{FF7Memory, ItemSlotIndex, MateriaInstance, MateriaStockIndex};
use lifestream_formats::{ItemInventorySlot, ITEM_STACK_LIMIT};

/// Outcome of a requested shop transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionOutcome {
    /// Inventory and gil changed successfully.
    Completed,
    /// Party gil is below the requested purchase total.
    InsufficientGil,
    /// Target item stack or materia inventory has no capacity.
    CapacityReached,
    /// Selected inventory slot is empty.
    EmptySlot,
    /// Kernel restrictions prohibit sale of the selected item.
    Restricted,
    /// Selected identity does not match the definition supplied by the catalog.
    InvalidSelection,
}

/// Purchases `quantity` normal items after validating gil and stack capacity.
pub fn buy_item(
    memory: &mut FF7Memory,
    definition: &ItemDefinition,
    quantity: u8,
) -> TransactionOutcome {
    let owned = memory.item_count(definition.id.raw());
    let equipped = memory
        .equipped_item_count(definition.id.raw())
        .min(u32::from(u8::MAX)) as u8;
    if quantity == 0 || owned.saturating_add(equipped).saturating_add(quantity) > ITEM_STACK_LIMIT {
        return TransactionOutcome::CapacityReached;
    }
    let total = definition.price.saturating_mul(u32::from(quantity));
    if memory.gil() < total {
        return TransactionOutcome::InsufficientGil;
    }
    if !memory.try_add_item_stack(&definition.id, quantity) {
        return TransactionOutcome::CapacityReached;
    }
    memory.remove_gil(total);
    TransactionOutcome::Completed
}

/// Purchases a zero-AP materia after validating gil and inventory capacity.
pub fn buy_materia(memory: &mut FF7Memory, definition: &MateriaDefinition) -> TransactionOutcome {
    if memory.gil() < definition.price {
        return TransactionOutcome::InsufficientGil;
    }
    if !memory.add_materia(MateriaInstance::Unmastered {
        id: definition.id.clone(),
        ap: 0,
    }) {
        return TransactionOutcome::CapacityReached;
    }
    memory.remove_gil(definition.price);
    TransactionOutcome::Completed
}

/// Sells `quantity` units from a stable normal-item inventory slot.
pub fn sell_item(
    memory: &mut FF7Memory,
    definition: &ItemDefinition,
    slot_index: usize,
    quantity: u8,
) -> TransactionOutcome {
    if !definition.sellable {
        return TransactionOutcome::Restricted;
    }
    let Some(index) = ItemSlotIndex::new(slot_index) else {
        return TransactionOutcome::InvalidSelection;
    };
    let slot = memory.item_inventory_slot(&index);
    let ItemInventorySlot::Occupied(mut stack) = slot else {
        return TransactionOutcome::EmptySlot;
    };
    if stack.item_id != definition.id || quantity == 0 || quantity > stack.quantity {
        return TransactionOutcome::InvalidSelection;
    }
    stack.quantity -= quantity;
    let replacement = if stack.quantity == 0 {
        ItemInventorySlot::Empty
    } else {
        ItemInventorySlot::Occupied(stack)
    };
    memory.set_item_inventory_slot(&index, replacement);
    memory.add_gil((definition.price / 2).saturating_mul(u32::from(quantity)));
    TransactionOutcome::Completed
}

/// Sells the typed materia stored at a stable inventory slot.
pub fn sell_materia(
    memory: &mut FF7Memory,
    definition: &MateriaDefinition,
    slot_index: usize,
) -> TransactionOutcome {
    let Some(index) = MateriaStockIndex::new(slot_index) else {
        return TransactionOutcome::InvalidSelection;
    };
    let slot = memory.party_materia(&index);
    let Some(instance) = slot else {
        return TransactionOutcome::EmptySlot;
    };
    if instance.id() != &definition.id {
        return TransactionOutcome::InvalidSelection;
    }
    let price = definition.sell_price(instance);
    if memory.take_party_materia(&index).is_none() {
        return TransactionOutcome::InvalidSelection;
    }
    memory.add_gil(price);
    TransactionOutcome::Completed
}
