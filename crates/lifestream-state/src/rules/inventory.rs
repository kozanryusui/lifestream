//! Item arrangement preserves original partition ordering and empty positions.

use crate::catalog::ItemCatalog;
use crate::{FF7Memory, ItemSlotIndex};
use lifestream_formats::{ItemInventorySlot, ITEM_SLOT_COUNT};

/// Selects the catalog-aware ordering applied to inventory positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemSort {
    /// Orders by field usability.
    Field,
    /// Orders by battle usability.
    Battle,
    /// Orders by throw eligibility.
    Throw,
    /// Orders by item identity.
    Type,
    /// Orders by localized name rank.
    Name,
    /// Orders by descending quantity.
    Most,
    /// Orders by ascending quantity.
    Least,
}

/// Arranges packed inventory positions using the selected inventory ordering.
pub fn arrange(memory: &mut FF7Memory, catalog: &ItemCatalog, mode: &ItemSort) {
    let mut entries: Vec<_> = (0..ITEM_SLOT_COUNT)
        .filter_map(ItemSlotIndex::new)
        .map(|index| {
            let key = match memory.item_inventory_slot(&index) {
                ItemInventorySlot::Empty => {
                    if *mode == ItemSort::Most {
                        0
                    } else {
                        20000
                    }
                }
                ItemInventorySlot::Occupied(stack) => {
                    let definition = catalog.item(&stack.item_id);
                    match mode {
                        ItemSort::Field => {
                            if definition.is_some_and(|item| item.usable_field) {
                                0
                            } else {
                                1
                            }
                        }
                        ItemSort::Battle => {
                            if definition.is_some_and(|item| item.usable_battle) {
                                0
                            } else {
                                1
                            }
                        }
                        ItemSort::Throw => {
                            if definition.is_some_and(|item| item.throwable) {
                                0
                            } else {
                                1
                            }
                        }
                        ItemSort::Type => i32::from(stack.item_id.raw()),
                        ItemSort::Name => {
                            definition.map_or(20000, |item| i32::from(item.name_rank))
                        }
                        ItemSort::Most => -i32::from(stack.quantity),
                        ItemSort::Least => i32::from(stack.quantity),
                    }
                }
            };
            (index, key)
        })
        .collect();
    let mut ranges = vec![(0, entries.len().saturating_sub(1))];
    while let Some((low, high)) = ranges.pop() {
        if low >= high || high >= entries.len() {
            continue;
        }
        let Some((_, pivot)) = entries.get(low) else {
            continue;
        };
        let pivot = *pivot;
        let mut left = low + 1;
        let mut right = high;
        while left < right {
            while left < right && entries.get(left).is_some_and(|(_, key)| *key <= pivot) {
                left += 1;
            }
            while left <= right && entries.get(right).is_some_and(|(_, key)| pivot <= *key) {
                right = right.saturating_sub(1);
            }
            if left < right {
                entries.swap(left, right);
                left += 1;
                right = right.saturating_sub(1);
            }
        }
        if entries.get(right).is_some_and(|(_, key)| pivot > *key) {
            entries.swap(low, right);
        }
        let end = if low < right { right - 1 } else { right };
        if low < end {
            ranges.push((low, end));
        }
        if left < high {
            ranges.push((left, high));
        }
    }
    let order: Vec<_> = entries.into_iter().map(|(index, _)| index).collect();
    let _ = memory.arrange_items(&order);
}
