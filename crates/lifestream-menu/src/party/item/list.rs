//! Item lists retain empty positions and clip text, icons, and quantities while scrolling.

use super::{
    state::{ItemFocus, ItemMenuState},
    ItemMenuUi,
};
use crate::art::MenuDraw;
use crate::party::item::layout;
use bevy::prelude::*;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::common::text::Character;
use lifestream_formats::ItemInventorySlot;
use lifestream_state::rules::menu_use;
use lifestream_state::{FF7Memory, ItemSlotIndex, KeyItemEntry};
use lifestream_ui::{canvas::UiCanvas, resources::FontColor, LifestreamUi, UiPointHighRes};

/// Returns the number of cells of the key item grid: 64, or more when the
/// listed extension items need more, rounded up to full rows of two.
pub(super) fn key_cells(memory: &FF7Memory) -> usize {
    (memory.key_item_entries().len().div_ceil(2) * 2).max(64)
}

/// Returns the name and the description of a key item menu entry.
fn key_text<'c>(
    catalog: &'c ItemCatalog,
    entry: &KeyItemEntry,
) -> Option<(&'c Vec<Character>, &'c Vec<Character>)> {
    match entry {
        KeyItemEntry::KeyItem(id) => catalog
            .key_items
            .get(usize::from(*id))
            .map(|item| (&item.name, &item.description)),
        KeyItemEntry::Extension(id) => catalog
            .extension_item(id)
            .map(|item| (&item.name, &item.description)),
    }
}

/// Draws clipped inventory rows and the scrollbar in native menu pixels.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut ItemMenuUi,
    canvas: &UiCanvas,
    state: &ItemMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    z: f32,
) {
    let keys = state.tab == 2;
    let (_selected, first) = if keys {
        (state.keys.selected, state.keys.first)
    } else if matches!(state.focus, ItemFocus::Customize) {
        (state.customize.selected, state.customize.first)
    } else {
        (state.inventory.selected, state.inventory.first)
    };
    let columns = if keys { 2 } else { 1 };
    let step = if keys { 36.0 } else { 37.0 };
    let offset = state.scroll.offset() * 9.0;
    let start = if offset > 0.0 {
        first.saturating_sub(1)
    } else {
        first
    };
    let key_entries = memory.key_item_entries();
    let cells = if keys { key_cells(memory) } else { 320 };
    for index in start * columns..((first + 11) * columns).min(cells) {
        let y = (index / columns) as f32 * step - first as f32 * step + offset;
        if keys {
            let Some((name, _)) = key_entries
                .get(index)
                .and_then(|entry| key_text(catalog, entry))
            else {
                continue;
            };
            ui.clipped_characters(
                commands,
                canvas,
                name,
                &mounted.available_text,
                UiPointHighRes::new(53 + (index % 2) * 293, 124.0 + y),
                z,
                1.0,
            );
        } else {
            let Some(slot) = ItemSlotIndex::new(index) else {
                continue;
            };
            let ItemInventorySlot::Occupied(stack) = memory.item_inventory_slot(&slot) else {
                continue;
            };
            let Some(item) = catalog.item(&stack.item_id) else {
                continue;
            };
            let source = menu_use::MenuUseSource::Item {
                slot,
                expected: stack.item_id.clone(),
            };
            let available = menu_use::availability(memory, catalog, &source).is_ok();
            let style = if available {
                &mounted.available_text
            } else {
                &mounted.disabled_text
            };
            ui.clipped_characters(
                commands,
                canvas,
                &item.name,
                style,
                UiPointHighRes::new(373, 109.0 + y),
                z,
                1.0,
            );
            let icon = ui.gui.shop_icons.item(&item.id).clone();
            ui.clipped_atlas_sprite(
                commands,
                canvas,
                &icon,
                UiPointHighRes::new(343, 105.0 + y),
                layout::LIST_CLIP_RECT,
                z,
            );
            super::quantity::draw(commands, ui, canvas, stack.quantity, available, y, z);
        }
    }
    ui.vertical_scrollbar(
        commands,
        canvas,
        layout::LIST_SCROLLBAR_RECT,
        10,
        if keys { cells / 2 } else { 320 },
        first,
        z,
    );
}

/// Draws the selected description and input cursors without replacing inventory rows.
pub(super) fn selection(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut ItemMenuUi,
    canvas: &UiCanvas,
    state: &ItemMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    z: f32,
) {
    let keys = state.tab == 2;
    let (selected, first) = if keys {
        (state.keys.selected, state.keys.first)
    } else if matches!(state.focus, ItemFocus::Customize) {
        (state.customize.selected, state.customize.first)
    } else {
        (state.inventory.selected, state.inventory.first)
    };
    let columns = if keys { 2 } else { 1 };
    let step = if keys { 36.0 } else { 37.0 };
    let offset = state.scroll.offset() * 9.0;
    let key_entries = memory.key_item_entries();
    let description = if keys {
        key_entries
            .get(selected)
            .and_then(|entry| key_text(catalog, entry))
            .map(|(_, description)| description)
    } else {
        ItemSlotIndex::new(selected).and_then(|slot| match memory.item_inventory_slot(&slot) {
            ItemInventorySlot::Occupied(stack) => {
                catalog.item(&stack.item_id).map(|item| &item.description)
            }
            ItemInventorySlot::Empty => None,
        })
    };
    if !matches!(state.focus, ItemFocus::Tabs) && !matches!(state.focus, ItemFocus::Arrange) {
        if let Some(description) = description {
            ui.characters(
                commands,
                canvas,
                description,
                FontColor::White,
                UiPointHighRes::new(27, 64),
                z,
                1.0,
            );
        }
    }
    if matches!(
        state.focus,
        ItemFocus::Inventory | ItemFocus::Customize | ItemFocus::Targets { .. } | ItemFocus::Keys
    ) {
        mounted.list_cursor = Some(ui.hand_cursor(
            commands,
            canvas,
            (),
            UiPointHighRes::new(
                if keys { 5 + selected % 2 * 293 } else { 298 },
                (if keys {
                    129.0
                } else if matches!(state.focus, ItemFocus::Customize) {
                    113.0
                } else {
                    109.0
                }) + (selected / columns).saturating_sub(first) as f32 * step,
            ),
            z + 0.5,
        ));
    }
    if let Some(source) = state
        .swap_source
        .filter(|_| matches!(state.focus, ItemFocus::Customize))
    {
        let y = 104.0 + (source as f32 - first as f32) * 37.0 + offset;
        if (102.0..456.0).contains(&y) {
            mounted.swap_cursor =
                Some(ui.hand_cursor(commands, canvas, (), UiPointHighRes::new(291, y), z + 0.6));
        }
    }
}
