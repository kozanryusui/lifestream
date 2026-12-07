//! Materia Sell content rendering lives here.
//!
//! This module draws selected materia summaries, inventory rows, cursors, and
//! page-owned content groups.

use super::*;
use crate::art::MenuDraw;
use lifestream_state::MateriaStockIndex;

/// Borrows values and surfaces used to draw selected materia content.
pub(super) struct MateriaSelection<'a> {
    /// Shop state selecting a materia inventory index.
    pub(super) state: &'a ShopState,
    /// Shop labels used by sale summary and detail content.
    pub(super) data: &'a ActiveShop,
    /// Materia definitions used by the selected inventory entry.
    pub(super) catalog: &'a ItemCatalog,
    /// Materia inventory, equipment, and gil values shown by the page.
    pub(super) memory: &'a FF7Memory,
    /// Sale-summary surface in logical UI pixels.
    pub(super) description: &'a UiWindowSurface,
    /// Selected-name surface in logical UI pixels.
    pub(super) name: &'a UiWindowSurface,
    /// Materia-detail surface in logical UI pixels.
    pub(super) detail: &'a UiWindowSurface,
}

/// Spawns selected materia summary, name, and AP detail groups.
pub(super) fn spawn_materia_selection_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    selection: &MateriaSelection<'_>,
) -> (Entity, Entity, Entity) {
    let state = selection.state;
    let data = selection.data;
    let catalog = selection.catalog;
    let memory = selection.memory;
    let description_content = ui.spawn_content(commands, selection.description);
    let name_content = ui.spawn_content(commands, selection.name);
    let detail_content = ui.spawn_content(commands, selection.detail);
    let Some(instance) = MateriaStockIndex::new(state.materia_sell.selected)
        .and_then(|index| memory.party_materia(&index))
    else {
        return (
            description_content.content_root,
            name_content.content_root,
            detail_content.content_root,
        );
    };
    let Some(definition) = catalog.materia(instance.id()) else {
        return (
            description_content.content_root,
            name_content.content_root,
            detail_content.content_root,
        );
    };
    spawn_materia_summary_content(
        commands,
        ui,
        &description_content,
        instance,
        definition,
        &data.text.shop.labels,
        memory,
    );
    materia_detail(
        commands,
        ui,
        &detail_content,
        instance,
        definition,
        catalog,
        data,
    );
    ui.characters(
        commands,
        &name_content,
        &definition.name,
        FontColor::White,
        UiPointHighRes::new(27, 13),
        CONTENT_Z,
        1.0,
    );
    (
        description_content.content_root,
        name_content.content_root,
        detail_content.content_root,
    )
}

/// Spawns selected materia prices and inventory counts.
pub(super) fn spawn_materia_summary_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    instance: &MateriaInstance,
    definition: &lifestream_app::resource::MateriaDefinition,
    labels: &ShopLabels,
    memory: &FF7Memory,
) {
    let current_price = definition.sell_price(instance);
    let owned = memory
        .iter_party_materia()
        .filter_map(Option::as_ref)
        .filter(|materia| materia.id() == &definition.id)
        .count() as u32;
    let equipped = memory.equipped_materia_count(definition.id.raw());
    for (text, value, x, y, value_x, value_y, width) in [
        (
            labels.price_through_ap,
            current_price,
            30,
            11,
            207,
            15,
            NumberFormat::digits(10),
        ),
        (
            labels.price_for_master,
            definition.mastered_sell_price(),
            30,
            37,
            207,
            41,
            NumberFormat::digits(10),
        ),
        (
            labels.gil_remaining,
            memory.gil().saturating_add(current_price),
            377,
            30,
            498,
            34,
            NumberFormat::digits(10),
        ),
        (
            labels.gil,
            memory.gil(),
            470,
            62,
            498,
            67,
            NumberFormat::digits(10),
        ),
        (
            labels.owned,
            owned,
            30,
            62,
            58,
            67,
            NumberFormat::digits(10),
        ),
        (
            labels.equipped,
            equipped,
            188,
            62,
            230,
            67,
            NumberFormat::digits(8),
        ),
    ] {
        ui.label(
            commands,
            surface,
            text,
            FontColor::Cyan,
            UiPointHighRes::new(x, y),
            CONTENT_Z,
            1.0,
        );
        ui.number(
            commands,
            surface,
            value,
            width,
            NumberColor::Normal,
            UiPointHighRes::new(value_x, value_y),
            CONTENT_Z,
        );
    }
}

/// Spawns visible materia inventory rows and their scrollbar.
pub(super) fn spawn_materia_rows_content(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
    start: usize,
) -> Entity {
    let content = ui.spawn_content(commands, surface);
    for index in start..start + layout::MATERIA_SELL_VISIBLE_ROWS {
        let Some(instance) =
            MateriaStockIndex::new(index).and_then(|index| memory.party_materia(&index))
        else {
            continue;
        };
        let Some(definition) = catalog.materia(instance.id()) else {
            continue;
        };
        let y = 21 + (index - start) * 26;
        materia_icon(
            commands,
            ui,
            &content,
            definition,
            UiPointHighRes::new(23, y),
        );
        ui.characters(
            commands,
            &content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(67, y),
            CONTENT_Z,
            1.0,
        );
    }
    ui.vertical_scrollbar(
        commands,
        &content,
        UiRectHighRes {
            x: 238,
            y: 8,
            width: 17,
            height: 277,
        },
        layout::MATERIA_SELL_VISIBLE_ROWS,
        layout::MATERIA_INVENTORY_CAPACITY,
        start,
        CONTENT_Z,
    );
    content.content_root
}

/// Spawns the materia inventory cursor group.
pub(super) fn spawn_materia_cursor_content(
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
        UiPointHighRes::new(-17, 25 + (state.materia_sell.selected - start) * 26),
        false,
    );
    content.content_root
}
