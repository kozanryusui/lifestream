//! Shop interaction state transitions live here.
//!
//! Confirmation and cancellation mutate [`ShopState`] and apply inventory
//! transactions. Navigation delegates selector movement to the navigation
//! module and remains independent of rendered entities.

use super::{
    data::{ShopDefinition, ShopOffer},
    layout,
    navigation::{horizontal, quantity},
    state::{ShopScreen, ShopState},
};
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::{ItemInventorySlot, ITEM_STACK_LIMIT};
use lifestream_media::audio::SoundEffect;
use lifestream_state::rules::shop::TransactionOutcome;
use lifestream_state::{FF7Memory, ItemSlotIndex};

/// Describes the observable result of a shop interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ShopInteraction {
    /// No shop state or inventory value changed.
    Unchanged,
    /// Selection or interaction mode changed.
    Moved,
    /// Cancellation changed the interaction mode.
    Cancelled,
    /// The menu owner must start the shop exit transition.
    CloseRequested,
    /// An inventory transaction produced the contained result.
    Transaction(TransactionOutcome),
}

impl ShopInteraction {
    /// Returns whether the active shop UI must reflect changed state.
    pub(super) fn changed(&self) -> bool {
        matches!(
            self,
            Self::Moved | Self::Cancelled | Self::Transaction(TransactionOutcome::Completed)
        )
    }

    /// Returns whether inventory or gil changed.
    pub(super) fn inventory_changed(&self) -> bool {
        matches!(self, Self::Transaction(TransactionOutcome::Completed))
    }

    /// Returns the menu sound associated with the interaction result.
    pub(super) fn sound(&self) -> Option<SoundEffect> {
        match self {
            Self::Unchanged => None,
            Self::Moved | Self::CloseRequested => Some(SoundEffect::Cursor),
            Self::Cancelled => Some(SoundEffect::Back),
            Self::Transaction(TransactionOutcome::Completed) => Some(SoundEffect::Transaction),
            Self::Transaction(_) => Some(SoundEffect::Error),
        }
    }
}

/// Applies cancellation to the current interaction mode.
pub(super) fn cancel(state: &mut ShopState) -> ShopInteraction {
    match &mut state.screen {
        ShopScreen::Root => return ShopInteraction::CloseRequested,
        ShopScreen::Buy { quantity_open } if *quantity_open => *quantity_open = false,
        ShopScreen::Buy { .. } | ShopScreen::SellCategory => state.screen = ShopScreen::Root,
        ShopScreen::ItemSell { quantity_open } if *quantity_open => *quantity_open = false,
        ShopScreen::ItemSell { .. } | ShopScreen::MateriaSell => {
            state.screen = ShopScreen::SellCategory;
        }
    }
    ShopInteraction::Cancelled
}

/// Applies repeatable navigation and quantity changes.
pub(super) fn navigate(
    input: &PlayerInput,
    state: &mut ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> bool {
    match state.screen {
        ShopScreen::Root => horizontal(input, &mut state.root_column, layout::ROOT_COMMAND_COUNT),
        ShopScreen::Buy {
            quantity_open: false,
        } => state
            .buy
            .navigate(input, &layout::buy_list(shop.offers.len()))
            .is_some(),
        ShopScreen::SellCategory => {
            horizontal(input, &mut state.sell_category, layout::SELL_CATEGORY_COUNT)
        }
        ShopScreen::ItemSell {
            quantity_open: false,
        } => state
            .item_sell
            .navigate(input, &layout::ITEM_SELL_LIST)
            .is_some(),
        ShopScreen::MateriaSell => state
            .materia_sell
            .navigate(input, &layout::MATERIA_SELL_LIST)
            .is_some(),
        ShopScreen::Buy {
            quantity_open: true,
        } => {
            let maximum = buy_maximum(state, shop, catalog, memory);
            quantity(input, &mut state.quantity, maximum)
        }
        ShopScreen::ItemSell {
            quantity_open: true,
        } => {
            let maximum = item_sale_maximum(state, memory);
            quantity(input, &mut state.quantity, maximum)
        }
    }
}

/// Returns the maximum purchasable quantity for the selected item offer.
fn buy_maximum(
    state: &ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> u8 {
    shop.offers
        .get(state.buy.selected)
        .and_then(|offer| match offer {
            ShopOffer::Item(id) => catalog.item(id),
            ShopOffer::Materia(_) | ShopOffer::Check(_) => None,
        })
        .map(|definition| {
            let owned = memory.item_count(definition.id.raw());
            let equipped = memory
                .equipped_item_count(definition.id.raw())
                .min(u32::from(u8::MAX)) as u8;
            let capacity = ITEM_STACK_LIMIT.saturating_sub(owned.saturating_add(equipped));
            let affordable = memory
                .gil()
                .checked_div(definition.price)
                .unwrap_or(u32::from(ITEM_STACK_LIMIT))
                .min(u32::from(ITEM_STACK_LIMIT)) as u8;
            capacity.min(affordable).max(1)
        })
        .unwrap_or(1)
}

/// Returns the maximum sellable quantity for the selected inventory entry.
fn item_sale_maximum(state: &ShopState, memory: &FF7Memory) -> u8 {
    ItemSlotIndex::new(state.item_sell.selected)
        .map(|index| memory.item_inventory_slot(&index))
        .map(|slot| match slot {
            ItemInventorySlot::Occupied(stack) => stack.quantity.min(ITEM_STACK_LIMIT),
            ItemInventorySlot::Empty => 1,
        })
        .unwrap_or(1)
}
