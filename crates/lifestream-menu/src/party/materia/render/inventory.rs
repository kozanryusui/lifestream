//! Normal Materia stock-list rendering lives here.

use super::MateriaMenuUi;
use crate::art::MenuDraw;
use crate::party::materia::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{resources::FontColor, LifestreamUi, UiPointHighRes};

use bevy::prelude::*;
use lifestream_formats::PARTY_MATERIA_SLOT_COUNT;
use lifestream_state::FF7Memory;

use super::super::state::{MateriaMenuFocus, MateriaMenuState};

/// Draws party materia inventory rows and scrollbar.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let first_visible = match &state.focus {
        MateriaMenuFocus::Stock { .. } => state.stock.first_visible,
        MateriaMenuFocus::Trash { first_visible, .. } => *first_visible,
        _ => 0,
    };
    for (row, entry) in memory
        .iter_party_materia()
        .skip(first_visible)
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
            &mounted.stock_content,
            &orb,
            UiPointHighRes::new(23, 21.0 + row as f32 * 26.0),
            5.0,
        );
        ui.characters(
            commands,
            &mounted.stock_content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(47, 21.0 + row as f32 * 26.0),
            5.0,
            1.0,
        );
    }
    ui.vertical_scrollbar(
        commands,
        &mounted.stock_content,
        layout::STOCK_SCROLLBAR_RECT,
        10,
        PARTY_MATERIA_SLOT_COUNT,
        first_visible,
        5.0,
    );
}
