//! Materia Check command-grid rendering lives here.

use super::MateriaMenuUi;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{resources::FontColor, LifestreamUi, UiPointHighRes};

use bevy::prelude::*;
use lifestream_state::FF7Memory;

use super::super::state::MateriaMenuState;

/// Draws available Check categories in four-row column order.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    selected: usize,
) {
    let families = super::super::abilities::families(memory, catalog, &state.party_slot);
    for (index, family) in families.iter().take(16).enumerate() {
        let column = index / 4;
        let row = index % 4;
        ui.label(
            commands,
            &mounted.detail_content,
            family.label(&ui.text),
            if index == selected {
                FontColor::White
            } else {
                FontColor::Normal
            },
            UiPointHighRes::new(
                57.0 + column as f32 * 73.0 + if column > 0 { 8.0 } else { 0.0 },
                36.0 + row as f32 * 26.0,
            ),
            6.0,
            1.0,
        );
    }
}
