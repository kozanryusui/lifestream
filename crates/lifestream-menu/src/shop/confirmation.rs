//! Shop confirmation transitions live here.
//!
//! Confirmation changes interaction modes or applies typed inventory
//! transactions. The caller owns sound feedback, fades, and visible UI updates.

use super::{
    data::{ShopDefinition, ShopOffer},
    interaction::ShopInteraction,
    state::{ShopScreen, ShopState},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::ItemInventorySlot;
use lifestream_state::rules::shop::{
    buy_item, buy_materia, sell_item, sell_materia, TransactionOutcome,
};
use lifestream_state::FF7Memory;
use lifestream_state::ItemSlotIndex;
use lifestream_state::MateriaStockIndex;

/// Applies confirmation to the current interaction mode.
pub(super) fn confirm(
    state: &mut ShopState,
    shop: &mut ShopDefinition,
    bought: &mut Vec<u32>,
    catalog: &ItemCatalog,
    memory: &mut FF7Memory,
) -> ShopInteraction {
    match state.screen {
        ShopScreen::Root => match state.root_column {
            0 => {
                state.screen = ShopScreen::Buy {
                    quantity_open: false,
                };
                ShopInteraction::Moved
            }
            1 => {
                state.screen = ShopScreen::SellCategory;
                ShopInteraction::Moved
            }
            _ => ShopInteraction::CloseRequested,
        },
        ShopScreen::Buy {
            quantity_open: false,
        } => confirm_buy_selection(state, shop, bought, catalog, memory),
        ShopScreen::SellCategory => {
            state.screen = if state.sell_category == 0 {
                ShopScreen::ItemSell {
                    quantity_open: false,
                }
            } else {
                ShopScreen::MateriaSell
            };
            ShopInteraction::Moved
        }
        ShopScreen::ItemSell {
            quantity_open: false,
        } => open_item_sale(state, catalog, memory),
        ShopScreen::MateriaSell => sell_selected_materia(state, catalog, memory),
        ShopScreen::Buy {
            quantity_open: true,
        } => buy_selected_quantity(state, shop, catalog, memory),
        ShopScreen::ItemSell {
            quantity_open: true,
        } => sell_selected_quantity(state, catalog, memory),
    }
}

/// Opens quantity selection or buys the selected materia.
fn confirm_buy_selection(
    state: &mut ShopState,
    shop: &mut ShopDefinition,
    bought: &mut Vec<u32>,
    catalog: &ItemCatalog,
    memory: &mut FF7Memory,
) -> ShopInteraction {
    let Some(offer) = shop.offers.get_mut(state.buy.selected) else {
        return ShopInteraction::Transaction(TransactionOutcome::InvalidSelection);
    };
    match offer {
        ShopOffer::Item(id) if catalog.item(id).is_some() => {
            state.quantity = 1;
            state.screen = ShopScreen::Buy {
                quantity_open: true,
            };
            ShopInteraction::Moved
        }
        ShopOffer::Item(_) => ShopInteraction::Transaction(TransactionOutcome::InvalidSelection),
        ShopOffer::Materia(id) => ShopInteraction::Transaction(
            catalog
                .materia(id)
                .map_or(TransactionOutcome::InvalidSelection, |definition| {
                    buy_materia(memory, definition)
                }),
        ),
        // A check offer sells once; its owner delivers what it holds.
        ShopOffer::Check(check) => ShopInteraction::Transaction(if check.sold {
            TransactionOutcome::Restricted
        } else if memory.gil() < check.price {
            TransactionOutcome::InsufficientGil
        } else {
            memory.remove_gil(check.price);
            check.sold = true;
            bought.push(check.id);
            TransactionOutcome::Completed
        }),
    }
}

/// Opens quantity selection for the selected inventory item.
fn open_item_sale(
    state: &mut ShopState,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> ShopInteraction {
    let Some(ItemInventorySlot::Occupied(stack)) = ItemSlotIndex::new(state.item_sell.selected)
        .map(|index| memory.item_inventory_slot(&index))
    else {
        return ShopInteraction::Transaction(TransactionOutcome::EmptySlot);
    };
    let Some(definition) = catalog.item(&stack.item_id) else {
        return ShopInteraction::Transaction(TransactionOutcome::InvalidSelection);
    };
    if !definition.sellable {
        return ShopInteraction::Transaction(TransactionOutcome::Restricted);
    }
    state.quantity = 1;
    state.screen = ShopScreen::ItemSell {
        quantity_open: true,
    };
    ShopInteraction::Moved
}

/// Sells the selected materia inventory entry.
fn sell_selected_materia(
    state: &ShopState,
    catalog: &ItemCatalog,
    memory: &mut FF7Memory,
) -> ShopInteraction {
    let Some(instance) = MateriaStockIndex::new(state.materia_sell.selected)
        .and_then(|index| memory.party_materia(&index))
    else {
        return ShopInteraction::Transaction(TransactionOutcome::EmptySlot);
    };
    let Some(definition) = catalog.materia(instance.id()) else {
        return ShopInteraction::Transaction(TransactionOutcome::InvalidSelection);
    };
    if definition.kept {
        return ShopInteraction::Transaction(TransactionOutcome::Restricted);
    }
    ShopInteraction::Transaction(sell_materia(
        memory,
        definition,
        state.materia_sell.selected,
    ))
}

/// Buys the quantity selected in the Buy modal.
fn buy_selected_quantity(
    state: &mut ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &mut FF7Memory,
) -> ShopInteraction {
    let Some(ShopOffer::Item(id)) = shop.offers.get(state.buy.selected) else {
        return ShopInteraction::Transaction(TransactionOutcome::InvalidSelection);
    };
    let outcome = catalog
        .item(id)
        .map_or(TransactionOutcome::InvalidSelection, |definition| {
            buy_item(memory, definition, state.quantity)
        });
    if outcome == TransactionOutcome::Completed {
        state.screen = ShopScreen::Buy {
            quantity_open: false,
        };
    }
    ShopInteraction::Transaction(outcome)
}

/// Sells the quantity selected in the Item Sell modal.
fn sell_selected_quantity(
    state: &mut ShopState,
    catalog: &ItemCatalog,
    memory: &mut FF7Memory,
) -> ShopInteraction {
    let Some(slot) = ItemSlotIndex::new(state.item_sell.selected)
        .map(|index| memory.item_inventory_slot(&index))
    else {
        return ShopInteraction::Transaction(TransactionOutcome::InvalidSelection);
    };
    let outcome = match slot {
        ItemInventorySlot::Occupied(stack) => catalog
            .item(&stack.item_id)
            .map_or(TransactionOutcome::InvalidSelection, |definition| {
                sell_item(memory, definition, state.item_sell.selected, state.quantity)
            }),
        ItemInventorySlot::Empty => TransactionOutcome::EmptySlot,
    };
    if outcome == TransactionOutcome::Completed {
        state.screen = ShopScreen::ItemSell {
            quantity_open: false,
        };
    }
    ShopInteraction::Transaction(outcome)
}
