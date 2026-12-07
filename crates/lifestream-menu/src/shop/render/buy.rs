//! Buy-page and equipment-comparison rendering lives here.
//!
//! The Buy page owns offer rows, counts, portraits, and selection
//! content. Quantity and equipment-detail windows remain modal roots.

use super::*;
use crate::art::MenuContext;

/// Draws Buy list, counts, description, and quantity summary.
pub(super) fn buy(
    ctx: &mut MenuContext,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> BuyPageEntities {
    let description = ctx
        .ui
        .spawn_screen_window(
            ctx.commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Front.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 51,
                width: 640,
                height: 51,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let description_content =
        spawn_buy_description_content(ctx.commands, ctx.ui, &description, state, shop, catalog);
    let list = ctx
        .ui
        .spawn_screen_window(
            ctx.commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Back.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 94,
                width: 454,
                height: 207,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let start = state.buy.first;
    let rows = spawn_buy_rows_content(ctx.commands, ctx.ui, &list, shop, catalog, start);
    let cursor = spawn_buy_cursor_content(ctx.commands, ctx.ui, &list, state, start);
    let counts = ctx
        .ui
        .spawn_screen_window(
            ctx.commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Middle.band(),
            },
            UiRectHighRes {
                x: 440,
                y: 94,
                width: 200,
                height: 207,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let (owned, equipped, _) = selected_offer_values(state, shop, catalog, memory);
    let counts_content = spawn_buy_counts_content(
        ctx.commands,
        ctx.ui,
        &counts,
        &data.text.shop.labels,
        memory,
        owned,
        equipped,
    );
    let detail = ctx
        .ui
        .spawn_screen_window(
            ctx.commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Back.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 301,
                width: 640,
                height: 178,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    character_portraits(
        ctx.commands,
        ctx.ui,
        &detail,
        memory,
        state.portrait_brightness(),
    );
    let comparison = spawn_buy_comparison_content(ctx, &detail, state, shop, catalog, memory);
    let modal = if state.screen.quantity_open() {
        selected_buy_item(state, shop, catalog)
            .map(|definition| spawn_buy_modal(ctx, screen, state, data, catalog, definition))
    } else {
        None
    };
    BuyPageEntities {
        description_surface: description,
        list_surface: list,
        counts_surface: counts,
        comparison_surface: detail,
        description: description_content,
        rows,
        cursor,
        counts: counts_content,
        comparison,
        modal,
    }
}

/// Spawns purchase quantity and equipment-detail modal windows.
pub(super) fn spawn_buy_modal(
    ctx: &mut MenuContext,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    catalog: &ItemCatalog,
    definition: &ItemDefinition,
) -> BuyModalEntities {
    let modal_root = ctx.ui.spawn_screen(ctx.commands, ());
    ctx.commands.entity(screen.root).add_child(modal_root.root);
    let start = state.buy.first;
    let selected_visible_row = state.buy.selected.saturating_sub(start);
    let quantity = ctx
        .ui
        .spawn_screen_window(
            ctx.commands,
            &modal_root,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Front.band(),
            },
            layout::buy_quantity(selected_visible_row),
            WindowMode::Normal,
            (),
        )
        .surface;
    ctx.ui.label(
        ctx.commands,
        &quantity,
        data.text.shop.labels.how_many,
        FontColor::Cyan,
        UiPointHighRes::new(10, 17),
        CONTENT_Z,
        1.0,
    );
    let quantity_content =
        spawn_buy_quantity_values(ctx.commands, ctx.ui, &quantity, state, definition.price);
    ctx.ui.label(
        ctx.commands,
        &quantity,
        data.text.shop.labels.total,
        FontColor::Cyan,
        UiPointHighRes::new(10, 45),
        CONTENT_Z,
        1.0,
    );
    let equipment_definition = catalog.equipment_for_item(&definition.id);
    if let Some((equipment_definition, materia_slots)) =
        equipment_definition.and_then(|equipment| {
            equipment
                .materia_slots
                .as_ref()
                .map(|slots| (equipment, slots))
        })
    {
        let equipment_surface = ctx
            .ui
            .spawn_screen_window(
                ctx.commands,
                &modal_root,
                UiWindowId::Shop {
                    depth: ShopWindowDepth::Dynamic.band(),
                },
                layout::buy_equipment(selected_visible_row),
                WindowMode::Normal,
                (),
            )
            .surface;
        equipment_detail(
            ctx,
            &equipment_surface,
            &equipment_definition.growth,
            materia_slots,
            &equipment_definition.materia_groups,
            data,
        );
    }
    BuyModalEntities {
        root: modal_root.root,
        quantity_surface: quantity,
        quantity: quantity_content,
        unit_price: definition.price,
    }
}

/// Resolves the normal-item definition selected by the Buy cursor.
pub(super) fn selected_buy_item<'a>(
    state: &ShopState,
    shop: &'a ShopDefinition,
    catalog: &'a ItemCatalog,
) -> Option<&'a ItemDefinition> {
    match resolve_selected_offer(state, shop, catalog)? {
        ResolvedShopOffer::Item(definition) => Some(definition),
        ResolvedShopOffer::Materia(_) | ResolvedShopOffer::Check(_) => None,
    }
}
