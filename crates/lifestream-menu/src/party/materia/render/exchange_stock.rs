//! Materia Exchange stock viewport rendering lives here.

use super::MateriaMenuUi;
use crate::art::MenuDraw;
use crate::party::materia::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{resources::FontColor, LifestreamUi, UiPointHighRes};

use bevy::prelude::*;
use lifestream_formats::PARTY_MATERIA_SLOT_COUNT;
use lifestream_state::FF7Memory;

/// Draws the Exchange stock viewport.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    exchange: &super::super::state::MateriaExchangeState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    for (row, entry) in memory
        .iter_party_materia()
        .skip(exchange.first_stock)
        .take(10)
        .enumerate()
    {
        let Some(instance) = entry else {
            continue;
        };
        let Some(definition) = catalog.materia(instance.id()) else {
            continue;
        };
        let orb = ui.gui.materia.orb(&definition.category).clone();
        ui.atlas_sprite(
            commands,
            &mounted.exchange_stock_content,
            &orb,
            UiPointHighRes::new(20, 11.0 + row as f32 * 36.0),
            5.0,
        );
        ui.characters(
            commands,
            &mounted.exchange_stock_content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(47, 13.0 + row as f32 * 36.0),
            5.0,
            1.0,
        );
    }
    ui.vertical_scrollbar(
        commands,
        &mounted.exchange_stock_content,
        layout::EXCHANGE_STOCK_SCROLLBAR_RECT,
        10,
        PARTY_MATERIA_SLOT_COUNT,
        exchange.first_stock,
        5.0,
    );
}
