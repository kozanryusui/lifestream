//! Magic grid ordering and retained blank cells live here.

use super::{state::MagicMenuState, MagicMenuUi};
use crate::art::MenuDraw;
use crate::party::magic::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::{CharacterAbility, CharacterState};

use bevy::prelude::*;
use lifestream_ui::{canvas::UiCanvas, LifestreamUi, UiPointHighRes};

use lifestream_formats::{MagicId, MateriaAbility, SummonId};
use lifestream_state::FF7Memory;

/// Returns learned cells with category-specific fixed grid capacity.
pub(super) fn cells<'a>(
    character: &'a CharacterState,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
    category: usize,
) -> Vec<Option<&'a CharacterAbility>> {
    let lookup = |id: MateriaAbility| character.abilities.iter().find(|ability| ability.id == id);
    if category == 1 {
        return (0..16)
            .map(|index| SummonId::new(index).and_then(|id| lookup(MateriaAbility::Summon(id))))
            .collect();
    }
    if category == 2 {
        return (0..24)
            .map(|index| {
                MagicId::new(0x48 + index).and_then(|id| lookup(MateriaAbility::Magic(id)))
            })
            .collect();
    }
    let learned = character
        .abilities
        .iter()
        .filter_map(|ability| match &ability.id {
            MateriaAbility::Magic(id) => Some(*id),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut result = catalog
        .magic_menu_cells(&memory.config().settings.magic_order(), &learned)
        .into_iter()
        .map(|id| id.and_then(|id| lookup(MateriaAbility::Magic(id))))
        .collect::<Vec<_>>();
    // The list holds at least 54 cells; the Aero spell can add a row.
    if result.len() < 54 {
        result.resize(54, None);
    }
    result
}

/// Draws clipped ability cells and the retained list cursor in native menu pixels.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut MagicMenuUi,
    canvas: &UiCanvas,
    state: &MagicMenuState,
    catalog: &ItemCatalog,
    cells: &[Option<&CharacterAbility>],
    z: f32,
) {
    let columns = if state.category == 0 { 3 } else { 2 };
    let first = state.lists.get(state.category).map_or(0, |list| list.first);
    let offset = state.scroll.offset() * 9.0;
    let start = if offset > 0.0 {
        first.saturating_sub(1)
    } else {
        first
    };
    for (index, cell) in cells
        .iter()
        .enumerate()
        .skip(start * columns)
        .take(columns * 8)
    {
        let Some(ability) = cell else {
            continue;
        };
        let Some(definition) = catalog.materia_ability(&ability.id) else {
            continue;
        };
        let (x, step) = if state.category == 0 {
            (77.0, 168.0)
        } else {
            (47.0, if state.category == 1 { 310.0 } else { 309.0 })
        };
        let style = if state.category != 0 || definition.menu_effect.is_some() {
            &mounted.available_text
        } else {
            &mounted.disabled_text
        };
        ui.clipped_characters(
            commands,
            canvas,
            &definition.name,
            style,
            UiPointHighRes::new(
                x + (index % columns) as f32 * step,
                223.0 + (index / columns) as f32 * 36.0 - first as f32 * 36.0 + offset,
            ),
            z,
            1.0,
        );
    }
    ui.vertical_scrollbar(
        commands,
        canvas,
        layout::LIST_SCROLLBAR_RECT,
        7,
        cells.len() / columns,
        first,
        z,
    );
}
