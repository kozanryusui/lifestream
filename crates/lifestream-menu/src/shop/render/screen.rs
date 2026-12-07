//! Shop screen and common page rendering lives here.
//!
//! This module owns screen and page roots, common header windows, Root commands,
//! and the Sell category selector.

use super::*;
use crate::art::MenuContext;

/// Shop window priority converted into increasing Bevy Z bands.
#[derive(Debug, Clone, Copy)]
pub(super) enum ShopWindowDepth {
    /// Quantity, title, and Buy description windows.
    Front,
    /// Equipment and sell-quantity windows.
    Dynamic,
    /// Command, count, category, and materia summary windows.
    Middle,
    /// Prompt, list, comparison, and materia detail windows.
    Back,
    /// Materia inventory window.
    Rear,
}

impl ShopWindowDepth {
    /// Returns the increasing Bevy Z band that preserves the menu's front-to-back order.
    pub(super) fn band(&self) -> u8 {
        match self {
            Self::Front => 50,
            Self::Dynamic => 40,
            Self::Middle => 30,
            Self::Back => 20,
            Self::Rear => 10,
        }
    }
}

/// Active screen ownership for the active shop session.
#[derive(Resource, Debug, Clone)]
pub(crate) struct ShopUiEntities {
    /// Screen root that owns all current and modal shop windows.
    pub(crate) screen: UiScreenHandle,
    /// Active page surfaces and entity handles.
    pub(in crate::shop) page: ShopPageEntities,
}

/// Spawns every window required by the current shop screen.
pub(crate) fn spawn_shop_screen(
    ctx: &mut MenuContext,
    state: &ShopState,
    data: &ActiveShop,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> ShopUiEntities {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let page = spawn_shop_ui(ctx, &screen, state, data, catalog, memory);
    ShopUiEntities { screen, page }
}

/// Spawns the current shop page beneath `screen`.
pub(crate) fn spawn_shop_ui(
    ctx: &mut MenuContext,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> ShopPageEntities {
    let shop = &data.definition;
    let page_root = ctx.ui.spawn_screen(ctx.commands, ());
    ctx.commands.entity(screen.root).add_child(page_root.root);
    let prompt = common(ctx.commands, ctx.ui, &page_root, state, data, shop);
    let content = match state.screen {
        ShopScreen::Root => {
            ShopPageContent::Root(root(ctx.commands, ctx.ui, &page_root, state, data))
        }
        ShopScreen::Buy { .. } => {
            ShopPageContent::Buy(buy(ctx, &page_root, state, data, shop, catalog, memory))
        }
        ShopScreen::SellCategory => ShopPageContent::SellCategory(sell_category(
            ctx.commands,
            ctx.ui,
            &page_root,
            state,
            data,
        )),
        ShopScreen::ItemSell { .. } => ShopPageContent::ItemSell(item_sell(
            ctx.commands,
            ctx.ui,
            &page_root,
            state,
            data,
            catalog,
            memory,
        )),
        ShopScreen::MateriaSell => ShopPageContent::MateriaSell(materia_sell(
            ctx.commands,
            ctx.ui,
            &page_root,
            state,
            data,
            catalog,
            memory,
        )),
    };
    ShopPageEntities {
        root: page_root,
        prompt,
        content,
    }
}

/// Despawns the shop screen hierarchy and removes its entity-handle resource.
pub(crate) fn remove_shop_screen(commands: &mut Commands, ui_entities: &ShopUiEntities) {
    commands.entity(ui_entities.screen.root).despawn();
    commands.remove_resource::<ShopUiEntities>();
}
