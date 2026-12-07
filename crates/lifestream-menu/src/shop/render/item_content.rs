//! Item Sell content rendering lives here.
//!
//! This module draws item descriptions, inventory rows, cursors, and quantity
//! values into page-owned surfaces.

use super::*;
use crate::art::MenuDraw;
use lifestream_state::ItemSlotIndex;

/// Spawns the selected item description group.
pub(super) fn spawn_item_description_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    if let Some(ItemInventorySlot::Occupied(stack)) =
        ItemSlotIndex::new(state.item_sell.selected).map(|index| memory.item_inventory_slot(&index))
    {
        if let Some(definition) = catalog.item(&stack.item_id) {
            ui.characters(
                commands,
                &content,
                &definition.description,
                FontColor::White,
                UiPointHighRes::new(27, 13),
                CONTENT_Z,
                1.0,
            );
        }
    }
    content.content_root
}

/// Spawns visible item-sale rows and their scrollbar.
pub(super) fn spawn_item_rows_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
    start_row: usize,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    for row in 0..layout::ITEM_SELL_VISIBLE_ROWS {
        for column in 0..layout::ITEM_SELL_COLUMNS {
            let index = (start_row + row) * layout::ITEM_SELL_COLUMNS + column;
            let Some(ItemInventorySlot::Occupied(stack)) =
                ItemSlotIndex::new(index).map(|index| memory.item_inventory_slot(&index))
            else {
                continue;
            };
            let Some(definition) = catalog.item(&stack.item_id) else {
                continue;
            };
            let x_high = 43 + column * 293;
            let y_high = 65 + row * 36;
            item_icon(
                commands,
                ui,
                &content,
                definition,
                UiPointHighRes::new(x_high, y_high),
            );
            ui.characters(
                commands,
                &content,
                &definition.name,
                if definition.sellable {
                    FontColor::White
                } else {
                    FontColor::Normal
                },
                UiPointHighRes::new(x_high + 30, y_high + 8),
                CONTENT_Z,
                1.0,
            );
            ui.number_multiplication_mark(
                commands,
                &content,
                UiPointHighRes::new(242 + column * 293, y_high + 13),
                CONTENT_Z,
            );
            ui.number(
                commands,
                &content,
                u32::from(stack.quantity),
                NumberFormat::digits(3).with_maximum(999),
                NumberColor::Normal,
                UiPointHighRes::new(244 + column * 294, y_high + 11),
                CONTENT_Z,
            );
        }
    }
    ui.vertical_scrollbar(
        commands,
        &content,
        UiRectHighRes {
            x: 618,
            y: 52,
            width: 17,
            height: 371,
        },
        layout::ITEM_SELL_VISIBLE_ROWS,
        layout::ITEM_INVENTORY_ROWS,
        start_row,
        CONTENT_Z,
    );
    content.content_root
}

/// Spawns the item-sale cursor group.
pub(super) fn spawn_item_cursor_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    start_row: usize,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    let selected_row = state.item_sell.selected / 2;
    cursor(
        commands,
        ui,
        &content,
        UiPointHighRes::new(
            5 + (state.item_sell.selected % 2) * 277,
            74 + (selected_row - start_row) * 36,
        ),
        state.screen.quantity_open(),
    );
    content.content_root
}

/// Spawns item-sale quantity values inside the side panel.
pub(super) fn spawn_item_quantity_values(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    values: &ItemSaleValues,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    let total = values.unit_price.saturating_mul(u32::from(state.quantity));
    for (value, value_y) in [
        (u32::from(state.quantity), 33),
        (total, 58),
        (values.gil.saturating_add(total), 110),
        (values.gil, 219),
        (values.owned, 292),
        (values.equipped, 343),
    ] {
        ui.number(
            commands,
            &content,
            value,
            NumberFormat::digits(10),
            NumberColor::Normal,
            UiPointHighRes::new(138, value_y),
            CONTENT_Z,
        );
    }
    content.content_root
}
