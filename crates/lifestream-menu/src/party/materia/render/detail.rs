//! Materia selection-dependent description and modal content lives here.

use super::MateriaMenuUi;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_state::MateriaStockIndex;
use lifestream_ui::{resources::FontColor, LifestreamUi, UiPointHighRes};

use bevy::prelude::*;
use lifestream_state::{EquipmentMateriaRow, FF7Memory, MateriaInstance};

use super::super::state::{
    MateriaMenuFocus, MateriaMenuState, MATERIA_ARRANGE_COMMANDS, MATERIA_TRASH_CHOICES,
};

/// Draws selection-dependent descriptions and lower-left content.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    if let Some(instance) = selected_materia(state, memory, catalog) {
        let Some(definition) = catalog.materia(instance.id()) else {
            return;
        };
        ui.characters(
            commands,
            &mounted.description_content,
            &definition.description,
            FontColor::White,
            UiPointHighRes::new(24, 13),
            5.0,
            1.0,
        );
        super::content::draw_materia(commands, ui, mounted, &instance, definition, catalog);
    }
    match &state.focus {
        MateriaMenuFocus::Arrange { command } => {
            for candidate in &MATERIA_ARRANGE_COMMANDS {
                ui.label(
                    commands,
                    &mounted.arrange_popup_content,
                    candidate.label(&ui.text.game.materia),
                    if candidate == command {
                        FontColor::White
                    } else {
                        FontColor::Normal
                    },
                    UiPointHighRes::new(13, 9.0 + candidate.row() as f32 * 26.0),
                    7.0,
                    1.0,
                );
            }
        }
        MateriaMenuFocus::Check { selected } => {
            super::check_grid::draw(commands, ui, mounted, state, memory, catalog, *selected)
        }
        MateriaMenuFocus::TrashConfirm { choice, .. } => {
            ui.label(
                commands,
                &mounted.trash_confirmation_content,
                ui.text.game.materia.remove_question,
                FontColor::White,
                UiPointHighRes::new(13, 13),
                7.0,
                1.0,
            );
            for candidate in &MATERIA_TRASH_CHOICES {
                ui.label(
                    commands,
                    &mounted.trash_confirmation_content,
                    candidate.label(&ui.text.game.materia),
                    if candidate == choice {
                        FontColor::White
                    } else {
                        FontColor::Normal
                    },
                    UiPointHighRes::new(107, 45.0 + candidate.row() as f32 * 28.0),
                    7.0,
                    1.0,
                );
            }
        }
        _ => {}
    }
}

/// Resolves the materia selected by the current focus.
fn selected_materia(
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> Option<MateriaInstance> {
    match &state.focus {
        MateriaMenuFocus::Sockets(slot) => {
            let record = CharacterState::party(memory, catalog, &state.party_slot).ok()?;
            let entries = match slot.row {
                EquipmentMateriaRow::Weapon => &record.materia_weapon,
                EquipmentMateriaRow::Armor => &record.materia_armor,
            };
            entries
                .get(slot.index.index())?
                .as_ref()
                .map(|materia| materia.instance.clone())
        }
        MateriaMenuFocus::Stock { .. } => MateriaStockIndex::new(state.stock.selected)
            .and_then(|index| memory.party_materia(&index))
            .cloned(),
        MateriaMenuFocus::Trash { selected, .. }
        | MateriaMenuFocus::TrashConfirm { selected, .. } => MateriaStockIndex::new(*selected)
            .and_then(|index| memory.party_materia(&index))
            .cloned(),
        _ => None,
    }
}
