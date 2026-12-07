//! Common shop page rendering lives here.
//!
//! This module draws prompt and title windows, Root commands, and the Sell
//! category selector.

use super::*;

/// Draws the persistent prompt and title windows.
pub(super) fn common(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    shop: &ShopDefinition,
) -> Entity {
    let prompt = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Back.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 0,
                width: 410,
                height: 51,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let prompt_text = spawn_prompt_content(commands, ui, &prompt, state, data);
    let title = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Front.band(),
            },
            UiRectHighRes {
                x: 404,
                y: 0,
                width: 236,
                height: 51,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    ui.centered_label(
        commands,
        &title,
        data.text
            .shop
            .titles
            .get(shop.title)
            .copied()
            .unwrap_or_default(),
        FontColor::White,
        UiPointHighRes::new(118, 13),
        CONTENT_Z,
        1.0,
    );
    prompt_text
}

/// Spawns prompt text selected by the current interaction state.
fn spawn_prompt_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    prompt: &UiWindowSurface,
    state: &ShopState,
    data: &ActiveShop,
) -> Entity {
    let text = prompt_text(state, data);
    let handle = ui.mutable_label(
        commands,
        prompt,
        text,
        FontColor::White,
        UiPointHighRes::new(20, 13),
        CONTENT_Z,
        1.0,
    );
    handle.root
}

/// Returns prompt text selected by the current interaction state.
pub(super) fn prompt_text<'a>(state: &ShopState, data: &'a ActiveShop) -> &'a str {
    match state.screen {
        ShopScreen::Root => data.text.shop.prompts.welcome,
        ShopScreen::Buy {
            quantity_open: false,
        } => data.text.shop.prompts.buy,
        ShopScreen::Buy {
            quantity_open: true,
        } => data.text.shop.prompts.buy_quantity,
        ShopScreen::ItemSell {
            quantity_open: false,
        }
        | ShopScreen::MateriaSell
        | ShopScreen::SellCategory => data.text.shop.prompts.sell,
        ShopScreen::ItemSell {
            quantity_open: true,
        } => data.text.shop.prompts.sell_quantity,
    }
}

/// Draws Root commands and selection cursor.
pub(super) fn root(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
) -> RootPageEntities {
    let selector = layout::root_selector(ui, &data.text.shop.labels.root_commands);
    let surface = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Middle.band(),
            },
            selector.rect,
            WindowMode::Normal,
            (),
        )
        .surface;
    for (column, command) in data.text.shop.labels.root_commands.iter().enumerate() {
        ui.label(
            commands,
            &surface,
            command,
            FontColor::White,
            UiPointHighRes::new(selector.columns.get(column).copied().unwrap_or(0), 13),
            CONTENT_Z,
            1.0,
        );
    }
    let cursor_surface = ui.spawn_content(commands, &surface);
    cursor(
        commands,
        ui,
        &cursor_surface,
        UiPointHighRes::new(
            selector
                .columns
                .get(state.root_column)
                .copied()
                .unwrap_or(0)
                + layout::ROOT_HAND_OFFSET,
            17,
        ),
        false,
    );
    RootPageEntities {
        cursor: cursor_surface.content_root,
    }
}

/// Draws the Item or Materia sale-category selector.
pub(super) fn sell_category(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
) -> SellCategoryPageEntities {
    let selector = layout::sell_selector(ui, &data.text.shop.labels.sell_categories);
    let _background = ui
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
    let surface = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Middle.band(),
            },
            selector.rect,
            WindowMode::Normal,
            (),
        )
        .surface;
    for (column, category) in data.text.shop.labels.sell_categories.iter().enumerate() {
        ui.label(
            commands,
            &surface,
            category,
            FontColor::White,
            UiPointHighRes::new(selector.columns.get(column).copied().unwrap_or(0), 12),
            CONTENT_Z,
            1.0,
        );
    }
    let cursor_surface = ui.spawn_content(commands, &surface);
    cursor(
        commands,
        ui,
        &cursor_surface,
        UiPointHighRes::new(
            selector
                .columns
                .get(state.sell_category)
                .copied()
                .unwrap_or(0)
                + layout::SELL_HAND_OFFSET,
            17,
        ),
        false,
    );
    SellCategoryPageEntities {
        cursor: cursor_surface.content_root,
    }
}
