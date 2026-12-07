//! Item Sell page update logic lives here.
//!
//! Interaction updates replace item selection, inventory, quantity, and modal content.

use super::update::{move_entity, update_prompt};
use super::*;

/// Applies Item Sell selection, quantity, and transaction updates.
pub(super) fn update_item_sell(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    page_root: &UiScreenHandle,
    prompt: Entity,
    entities: &mut ItemSellPageEntities,
    update: &ShopUpdateData<'_>,
    transforms: &mut Query<&mut Transform>,
) {
    let previous = update.previous;
    let state = update.state;
    let data = update.active_shop;
    let catalog = update.catalog;
    let memory = update.memory;
    let modal_changed = previous.screen.quantity_open() != state.screen.quantity_open();
    if modal_changed {
        update_prompt(commands, prompt, state, data);
        commands.entity(entities.cursor).despawn();
        entities.cursor = spawn_item_cursor_content(
            commands,
            ui,
            &entities.surface,
            state,
            state.item_sell.first,
        );
        if state.screen.quantity_open() {
            entities.modal = selected_item_sale(state, catalog, memory)
                .map(|values| sell_quantity(commands, ui, page_root, state, data, values));
        } else {
            if let Some(modal) = entities.modal.take() {
                commands.entity(modal.root).despawn();
            }
            if update.inventory_changed {
                refresh_item_inventory(commands, ui, entities, update);
            }
        }
        return;
    }
    if previous.item_sell.selected != state.item_sell.selected {
        commands.entity(entities.description).despawn();
        entities.description =
            spawn_item_description_content(commands, ui, &entities.surface, state, catalog, memory);
        let start = state.item_sell.first;
        let previous_start = previous.item_sell.first;
        move_entity(
            transforms,
            entities.cursor,
            UiDeltaHighRes::new(
                (i16::try_from(state.item_sell.selected % layout::ITEM_SELL_COLUMNS).unwrap_or(0)
                    - i16::try_from(previous.item_sell.selected % layout::ITEM_SELL_COLUMNS)
                        .unwrap_or(0))
                    * 277,
                (i16::try_from(state.item_sell.selected / layout::ITEM_SELL_COLUMNS - start)
                    .unwrap_or(0)
                    - i16::try_from(
                        previous.item_sell.selected / layout::ITEM_SELL_COLUMNS - previous_start,
                    )
                    .unwrap_or(0))
                    * 36,
            ),
        );
        if previous_start != start {
            commands.entity(entities.rows).despawn();
            entities.rows =
                spawn_item_rows_content(commands, ui, &entities.surface, catalog, memory, start);
        }
    } else if previous.quantity != state.quantity {
        if let Some(modal) = entities.modal.as_mut() {
            commands.entity(modal.quantity).despawn();
            modal.quantity =
                spawn_item_quantity_values(commands, ui, &modal.surface, state, &modal.values);
        }
    }
}

/// Replaces Item Sell description and visible inventory rows.
fn refresh_item_inventory(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    entities: &mut ItemSellPageEntities,
    update: &ShopUpdateData<'_>,
) {
    let state = update.state;
    let catalog = update.catalog;
    let memory = update.memory;
    commands.entity(entities.description).despawn();
    commands.entity(entities.rows).despawn();
    entities.description =
        spawn_item_description_content(commands, ui, &entities.surface, state, catalog, memory);
    entities.rows = spawn_item_rows_content(
        commands,
        ui,
        &entities.surface,
        catalog,
        memory,
        state.item_sell.first,
    );
}
