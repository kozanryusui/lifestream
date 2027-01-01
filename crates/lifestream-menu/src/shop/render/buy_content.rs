//! Buy page content rendering lives here.
//!
//! This module draws offer descriptions, rows, cursors, counts, comparisons,
//! and quantity values into page-owned surfaces.

use super::offer::ResolvedShopOffer;
use super::*;
use crate::art::{MenuContext, MenuDraw};
use crate::shop::ShopOfferShown;
use lifestream_state::character_state::CharacterState;

/// Spawns the selected Buy offer description group.
pub(super) fn spawn_buy_description_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    if let Some(offer) = resolve_selected_offer(state, shop, catalog) {
        ui.characters(
            commands,
            &content,
            offer.description(),
            FontColor::White,
            UiPointHighRes::new(27, 13),
            CONTENT_Z,
            1.0,
        );
    }
    content.content_root
}

/// Spawns visible Buy offer rows and their scrollbar.
pub(super) fn spawn_buy_rows_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    start: usize,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    for (row, offer) in shop
        .offers
        .iter()
        .skip(start)
        .take(layout::BUY_VISIBLE_ROWS)
        .enumerate()
    {
        let Some(offer) = resolve_offer(offer, catalog) else {
            continue;
        };
        if let ResolvedShopOffer::Check(check) = &offer {
            commands.write_message(ShopOfferShown { offer: check.id });
        }
        draw_offer(
            commands,
            ui,
            &content,
            &offer,
            17 + i16::try_from(row).unwrap_or(0) * 36,
        );
    }
    if shop.offers.len() > layout::BUY_VISIBLE_ROWS {
        ui.vertical_scrollbar(
            commands,
            &content,
            UiRectHighRes {
                x: 426,
                y: 7,
                width: 17,
                height: 194,
            },
            layout::BUY_VISIBLE_ROWS,
            shop.offers.len(),
            start,
            CONTENT_Z,
        );
    }
    content.content_root
}

/// Spawns the Buy offer cursor group.
pub(super) fn spawn_buy_cursor_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    start: usize,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    cursor(
        commands,
        ui,
        &content,
        UiPointHighRes::new(0, 24 + (state.buy.selected - start) * 36),
        state.screen.quantity_open(),
    );
    content.content_root
}

/// Spawns Buy gil, owned, and equipped labels and values.
pub(super) fn spawn_buy_counts_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    labels: &ShopLabels,
    memory: &FF7Memory,
    owned: u32,
    equipped: u32,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    for (text, value, y, value_y) in [
        (labels.gil, memory.gil(), 21, 47),
        (labels.owned, owned, 94, 120),
        (labels.equipped, equipped, 146, 172),
    ] {
        ui.label(
            commands,
            &content,
            text,
            FontColor::Cyan,
            UiPointHighRes::new(30, y),
            CONTENT_Z,
            1.0,
        );
        ui.number(
            commands,
            &content,
            value,
            NumberFormat::digits(10),
            NumberColor::Normal,
            UiPointHighRes::new(25, value_y),
            CONTENT_Z,
        );
    }
    content.content_root
}

/// Spawns selected-equipment comparison values without replacing portraits.
pub(super) fn spawn_buy_comparison_content(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    state: &ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> Entity {
    let content = ctx.ui.spawn_content(ctx.commands, surface);
    let Some(ResolvedShopOffer::Item(definition)) = resolve_selected_offer(state, shop, catalog)
    else {
        return content.content_root;
    };
    let Some(offered_equipment) = catalog.equipment_for_item(&definition.id) else {
        return content.content_root;
    };
    if offered_equipment.category() == EquipmentCategory::Accessory {
        return content.content_root;
    };

    for character in memory.available_characters() {
        if !offered_equipment.can_equip(&character) {
            continue;
        }
        let record_index = character.to_raw();
        let Ok(current) = CharacterState::read(memory, catalog, &character) else {
            continue;
        };
        let current_attack = current.weapon.comparison.attack;
        let current_defense = current.armor.comparison.defense;
        let (offered_attack, offered_defense) = match offered_equipment.category() {
            EquipmentCategory::Weapon => (offered_equipment.comparison.attack, current_defense),
            EquipmentCategory::Armor => (current_attack, offered_equipment.comparison.defense),
            EquipmentCategory::Accessory => continue,
        };
        let grid_x = i16::from(record_index % 3) * 189;
        let grid_y = i16::from(record_index / 3) * 54;
        draw_comparison_row(
            ctx,
            &content,
            0x21,
            current_attack,
            offered_attack,
            grid_x,
            14 + grid_y,
            19 + grid_y,
        );
        draw_comparison_row(
            ctx,
            &content,
            0x24,
            current_defense,
            offered_defense,
            grid_x,
            40 + grid_y,
            44 + grid_y,
        );
    }
    content.content_root
}

/// Spawns quantity and total values inside the Buy quantity window.
pub(super) fn spawn_buy_quantity_values(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &ShopState,
    price: u32,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    for (value, point) in [
        (u32::from(state.quantity), UiPointHighRes::new(67, 21)),
        (
            price.saturating_mul(u32::from(state.quantity)),
            UiPointHighRes::new(67, 49),
        ),
    ] {
        ui.number(
            commands,
            &content,
            value,
            NumberFormat::digits(10),
            NumberColor::Normal,
            point,
            CONTENT_Z,
        );
    }
    content.content_root
}
