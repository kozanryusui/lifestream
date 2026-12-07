//! Buy page update logic lives here.
//!
//! Interaction updates replace Buy selection, quantity, count, and modal content.

use super::update::{move_entity, update_prompt};
use super::*;
use crate::art::MenuContext;

/// Applies Buy selection, quantity, and transaction updates.
pub(super) fn update_buy(
    ctx: &mut MenuContext,
    page_root: &UiScreenHandle,
    prompt: Entity,
    entities: &mut BuyPageEntities,
    update: &ShopUpdateData<'_>,
    transforms: &mut Query<&mut Transform>,
) {
    let previous = update.previous;
    let state = update.state;
    let data = update.active_shop;
    let shop = &update.active_shop.definition;
    let catalog = update.catalog;
    let modal_changed = previous.screen.quantity_open() != state.screen.quantity_open();
    if modal_changed {
        update_prompt(ctx.commands, prompt, state, data);
        ctx.commands.entity(entities.cursor).despawn();
        entities.cursor = spawn_buy_cursor_content(
            ctx.commands,
            ctx.ui,
            &entities.list_surface,
            state,
            state.buy.first,
        );
        if state.screen.quantity_open() {
            entities.modal = selected_buy_item(state, shop, catalog).map(|definition| {
                spawn_buy_modal(ctx, page_root, state, data, catalog, definition)
            });
        } else {
            if let Some(modal) = entities.modal.take() {
                ctx.commands.entity(modal.root).despawn();
            }
            if update.inventory_changed {
                refresh_buy_counts(ctx.commands, ctx.ui, entities, update);
            }
        }
        return;
    }
    if previous.buy.selected != state.buy.selected {
        refresh_buy_selection(ctx, entities, update, transforms);
    } else if previous.quantity != state.quantity {
        if let Some(modal) = entities.modal.as_mut() {
            ctx.commands.entity(modal.quantity).despawn();
            modal.quantity = spawn_buy_quantity_values(
                ctx.commands,
                ctx.ui,
                &modal.quantity_surface,
                state,
                modal.unit_price,
            );
        }
    } else if update.inventory_changed {
        refresh_buy_counts(ctx.commands, ctx.ui, entities, update);
    }
}

/// Replaces Buy selection-dependent content.
fn refresh_buy_selection(
    ctx: &mut MenuContext,
    entities: &mut BuyPageEntities,
    update: &ShopUpdateData<'_>,
    transforms: &mut Query<&mut Transform>,
) {
    let previous = update.previous;
    let state = update.state;
    let data = update.active_shop;
    let shop = &update.active_shop.definition;
    let catalog = update.catalog;
    let memory = update.memory;
    for entity in [
        &mut entities.description,
        &mut entities.counts,
        &mut entities.comparison,
    ] {
        ctx.commands.entity(*entity).despawn();
    }
    entities.description = spawn_buy_description_content(
        ctx.commands,
        ctx.ui,
        &entities.description_surface,
        state,
        shop,
        catalog,
    );
    let (owned, equipped, _) = selected_offer_values(state, shop, catalog, memory);
    entities.counts = spawn_buy_counts_content(
        ctx.commands,
        ctx.ui,
        &entities.counts_surface,
        &data.text.shop.labels,
        memory,
        owned,
        equipped,
    );
    entities.comparison = spawn_buy_comparison_content(
        ctx,
        &entities.comparison_surface,
        state,
        shop,
        catalog,
        memory,
    );
    let start = state.buy.first;
    let previous_start = previous.buy.first;
    move_entity(
        transforms,
        entities.cursor,
        UiDeltaHighRes::new(
            0,
            (i16::try_from(state.buy.selected - start).unwrap_or(0)
                - i16::try_from(previous.buy.selected - previous_start).unwrap_or(0))
                * 36,
        ),
    );
    if previous_start != start {
        ctx.commands.entity(entities.rows).despawn();
        entities.rows = spawn_buy_rows_content(
            ctx.commands,
            ctx.ui,
            &entities.list_surface,
            shop,
            catalog,
            start,
        );
    }
}

/// Replaces Buy gil and inventory-count content, and the offer rows, which
/// show a bought check offer as sold.
fn refresh_buy_counts(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    entities: &mut BuyPageEntities,
    update: &ShopUpdateData<'_>,
) {
    let state = update.state;
    let data = update.active_shop;
    let shop = &update.active_shop.definition;
    let catalog = update.catalog;
    let memory = update.memory;
    commands.entity(entities.counts).despawn();
    let (owned, equipped, _) = selected_offer_values(state, shop, catalog, memory);
    entities.counts = spawn_buy_counts_content(
        commands,
        ui,
        &entities.counts_surface,
        &data.text.shop.labels,
        memory,
        owned,
        equipped,
    );
    commands.entity(entities.rows).despawn();
    entities.rows = spawn_buy_rows_content(
        commands,
        ui,
        &entities.list_surface,
        shop,
        catalog,
        state.buy.first,
    );
}
