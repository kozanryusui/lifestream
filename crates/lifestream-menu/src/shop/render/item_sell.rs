//! Normal-item sale rendering lives here.
//!
//! The active item inventory page owns its rows, cursor, description, and
//! sale quantity modal. Transaction mutation remains in the shop transaction module.

use super::*;
use lifestream_state::ItemSlotIndex;

/// Draws the two-column item inventory and sale quantity panel.
pub(super) fn item_sell(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> ItemSellPageEntities {
    let surface = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Back.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 51,
                width: 640,
                height: 429,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let start_row = state.item_sell.first;
    let description =
        spawn_item_description_content(commands, ui, &surface, state, catalog, memory);
    let rows = spawn_item_rows_content(commands, ui, &surface, catalog, memory, start_row);
    let cursor = spawn_item_cursor_content(commands, ui, &surface, state, start_row);
    let modal = if state.screen.quantity_open() {
        selected_item_sale(state, catalog, memory)
            .map(|values| sell_quantity(commands, ui, screen, state, data, values))
    } else {
        None
    };
    ItemSellPageEntities {
        surface,
        description,
        rows,
        cursor,
        modal,
    }
}

/// Draws the normal-item sale quantity panel.
pub(super) fn sell_quantity(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    values: ItemSaleValues,
) -> ItemSellModalEntities {
    let modal_root = ui.spawn_screen(commands, ());
    commands.entity(screen.root).add_child(modal_root.root);
    let panel = ui
        .spawn_screen_window(
            commands,
            &modal_root,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Dynamic.band(),
            },
            layout::sell_quantity(state.item_sell.selected.is_multiple_of(2)),
            WindowMode::Normal,
            (),
        )
        .surface;
    for (text, label_x, label_y) in [
        (data.text.shop.labels.how_many, 30, 28),
        (data.text.shop.labels.total, 30, 54),
        (data.text.shop.labels.gil_remaining, 30, 80),
        (data.text.shop.labels.gil, 110, 189),
        (data.text.shop.labels.owned, 110, 262),
        (data.text.shop.labels.equipped, 110, 313),
    ] {
        ui.label(
            commands,
            &panel,
            text,
            FontColor::Cyan,
            UiPointHighRes::new(label_x, label_y),
            CONTENT_Z,
            1.0,
        );
    }
    let quantity = spawn_item_quantity_values(commands, ui, &panel, state, &values);
    ItemSellModalEntities {
        root: modal_root.root,
        surface: panel,
        quantity,
        values,
    }
}

/// Resolves stable display values for the selected Item Sell inventory entry.
pub(super) fn selected_item_sale(
    state: &ShopState,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> Option<ItemSaleValues> {
    let ItemInventorySlot::Occupied(stack) = ItemSlotIndex::new(state.item_sell.selected)
        .map(|index| memory.item_inventory_slot(&index))?
    else {
        return None;
    };
    let definition = catalog.item(&stack.item_id)?;
    Some(ItemSaleValues {
        unit_price: definition.price / 2,
        gil: memory.gil(),
        owned: u32::from(stack.quantity),
        equipped: memory.equipped_item_count(definition.id.raw()),
    })
}
