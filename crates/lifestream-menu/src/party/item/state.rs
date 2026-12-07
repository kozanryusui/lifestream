//! Item selectors and elapsed-time animation state belong to the party session.

use crate::party::presentation;
use crate::widgets::{RowScroll, ScrollList};
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::ItemInventorySlot;
use lifestream_state::character_state::CharacterState;
use lifestream_state::rules::{inventory::ItemSort, menu_use::MenuUseSource};
use lifestream_state::{FF7Memory, ItemSlotIndex};

/// Identifies the active Item selector.
#[derive(Debug, Clone)]
pub(super) enum ItemFocus {
    /// Selects Use, Arrange, or Key Items.
    Tabs,
    /// Selects a fixed inventory position.
    Inventory,
    /// Selects recipients for the current item.
    Targets {
        /// Inventory identity revalidated before every use.
        source: MenuUseSource,
        /// Whether the effect requires all occupied party slots.
        all: bool,
    },
    /// Inspects owned key items.
    Keys,
    /// Selects an arrangement operation.
    Arrange,
    /// Exchanges inventory positions in two confirmations.
    Customize,
}

/// Retains Item interaction state until its screen closes.
#[derive(Debug)]
pub(crate) struct ItemMenuState {
    /// Display snapshots in active-party order, refreshed after character transactions.
    pub(super) characters: [Option<CharacterState>; 3],
    /// Active selector owned by input handling.
    pub(super) focus: ItemFocus,
    /// Selected tab in Use, Arrange, Key Items order.
    pub(super) tab: usize,
    /// Selected inventory position, including empty slots, and the first visible row.
    pub(super) inventory: ScrollList,
    /// Independent Customize position and first visible row.
    pub(super) customize: ScrollList,
    /// Latched Customize source until the second confirmation or cancellation.
    pub(super) swap_source: Option<usize>,
    /// Selected key-item cell of the key item grid and the first visible row.
    pub(super) keys: ScrollList,
    /// Selected arrangement operation in the eight-entry popup.
    pub(super) arrange: ArrangeChoice,
    /// Selected active-party row, including empty rows.
    pub(super) target: usize,
    /// Elapsed real seconds used by blinking and cycling cursors.
    pub(super) elapsed: f32,
    /// Four-frame row transition of the lists.
    pub(super) scroll: RowScroll,
    /// Feedback record index and elapsed real seconds.
    pub(super) message: Option<(usize, f32)>,
}

impl ItemMenuState {
    /// Allows scripted navigation when scrolling and feedback no longer consume input.
    pub(crate) fn accepts_scripted_input(&self) -> bool {
        !self.scroll.running() && self.message.is_none()
    }

    /// Opens directly in Use with the first inventory position selected.
    pub(crate) fn new(memory: &FF7Memory, catalog: &ItemCatalog) -> Self {
        Self {
            characters: presentation::characters(memory, catalog),
            focus: ItemFocus::Inventory,
            tab: 0,
            inventory: ScrollList::default(),
            customize: ScrollList::default(),
            swap_source: None,
            keys: ScrollList::default(),
            arrange: ArrangeChoice::Customize,
            target: 0,
            elapsed: 0.0,
            scroll: RowScroll::default(),
            message: None,
        }
    }

    /// Resolves the selected inventory position into a guarded action source.
    pub(super) fn selected_source(&self, memory: &FF7Memory) -> Option<MenuUseSource> {
        let slot = ItemSlotIndex::new(self.inventory.selected)?;
        let ItemInventorySlot::Occupied(stack) = memory.item_inventory_slot(&slot) else {
            return None;
        };
        Some(MenuUseSource::Item {
            slot,
            expected: stack.item_id,
        })
    }
}

/// Selects manual exchange or a game-owned inventory ordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ArrangeChoice {
    /// Exchanges inventory positions through two confirmations.
    Customize,
    /// Applies the selected game-owned sort policy.
    Sort(ItemSort),
}

impl ArrangeChoice {
    /// Choices in displayed row order, retained independently of inventory size.
    pub(super) const ALL: [Self; 8] = [
        Self::Customize,
        Self::Sort(ItemSort::Field),
        Self::Sort(ItemSort::Battle),
        Self::Sort(ItemSort::Throw),
        Self::Sort(ItemSort::Type),
        Self::Sort(ItemSort::Name),
        Self::Sort(ItemSort::Most),
        Self::Sort(ItemSort::Least),
    ];
    /// Resolves the choice to its native popup row.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::Customize => 0,
            Self::Sort(ItemSort::Field) => 1,
            Self::Sort(ItemSort::Battle) => 2,
            Self::Sort(ItemSort::Throw) => 3,
            Self::Sort(ItemSort::Type) => 4,
            Self::Sort(ItemSort::Name) => 5,
            Self::Sort(ItemSort::Most) => 6,
            Self::Sort(ItemSort::Least) => 7,
        }
    }
}
