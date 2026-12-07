//! Materia Exchange character, equipment, and stock rendering lives here.

use super::MateriaMenuUi;
use crate::art::{MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use crate::party::materia::layout;
use lifestream_app::resource::{EquipmentDefinition, ItemCatalog};
use lifestream_state::character_state::{CharacterState, EquippedMateria};
use lifestream_state::MateriaStockIndex;
use lifestream_ui::{resources::FontColor, UiDeltaHighRes, UiPointHighRes, UiRectHighRes};

use bevy::prelude::*;
use lifestream_state::{EquipmentMateriaRow, FF7Memory};

use super::super::state::{MateriaExchangeFocus, MateriaMenuFocus, MateriaMenuState};

/// Draws Exchange content when its focus is active.
pub(super) fn draw(
    ctx: &mut MenuContext,
    mounted: &MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let MateriaMenuFocus::Exchange(exchange) = &state.focus else {
        return;
    };
    let characters: Vec<_> = memory.available_characters().collect();
    for (visible, character) in characters
        .iter()
        .skip(exchange.first_character)
        .take(4)
        .enumerate()
    {
        let Ok(record) = CharacterState::read(memory, catalog, character) else {
            continue;
        };
        let y = 9.0 + visible as f32 * 94.0;
        ctx.ui.characters(
            ctx.commands,
            &mounted.exchange_characters_content,
            &record.name,
            FontColor::White,
            UiPointHighRes::new(55, y),
            5.0,
            1.0,
        );
        draw_row(
            ctx,
            mounted,
            catalog,
            ctx.ui.text.game.materia.weapon,
            &record.weapon,
            &record.materia_weapon,
            y + 23.0,
        );
        draw_row(
            ctx,
            mounted,
            catalog,
            ctx.ui.text.game.materia.armor,
            &record.armor,
            &record.materia_armor,
            y + 49.0,
        );
    }
    ctx.ui.vertical_scrollbar(
        ctx.commands,
        &mounted.exchange_characters_content,
        layout::EXCHANGE_CHARACTERS_SCROLLBAR_RECT,
        4,
        characters.len(),
        exchange.first_character,
        5.0,
    );
    super::exchange_stock::draw(ctx.commands, ctx.ui, mounted, exchange, memory, catalog);
    let selected_instance = match exchange.focus {
        MateriaExchangeFocus::Equipment => characters
            .get(exchange.character_index)
            .and_then(|character| CharacterState::read(memory, catalog, character).ok())
            .and_then(|record| {
                let entries = match exchange.row {
                    EquipmentMateriaRow::Weapon => &record.materia_weapon,
                    EquipmentMateriaRow::Armor => &record.materia_armor,
                };
                entries
                    .get(exchange.slot.index())
                    .and_then(Option::as_ref)
                    .map(|materia| materia.instance.clone())
            }),
        MateriaExchangeFocus::Stock => MateriaStockIndex::new(exchange.stock)
            .and_then(|index| memory.party_materia(&index))
            .cloned(),
        MateriaExchangeFocus::RowOperation { .. } => None,
    };
    let Some(instance) = selected_instance else {
        return;
    };
    let Some(definition) = catalog.materia(instance.id()) else {
        return;
    };
    let orb = ctx.ui.gui.materia.orb(&definition.category).clone();
    ctx.ui.atlas_sprite(
        ctx.commands,
        &mounted.exchange_selected_content,
        &orb,
        UiPointHighRes::new(27, 11),
        5.0,
    );
    ctx.ui.characters(
        ctx.commands,
        &mounted.exchange_selected_content,
        &definition.name,
        FontColor::White,
        UiPointHighRes::new(54, 13),
        5.0,
        1.0,
    );
    ctx.ui.characters(
        ctx.commands,
        &mounted.exchange_description_content,
        &definition.description,
        FontColor::White,
        UiPointHighRes::new(16, 13),
        5.0,
        1.0,
    );
}

/// Draws a character equipment materia row.
fn draw_row(
    ctx: &mut MenuContext,
    mounted: &MateriaMenuUi,
    catalog: &ItemCatalog,
    label: &str,
    definition: &EquipmentDefinition,
    contents: &[Option<EquippedMateria>; 8],
    y: f32,
) {
    ctx.ui.label(
        ctx.commands,
        &mounted.exchange_characters_content,
        label,
        FontColor::Cyan,
        UiPointHighRes::new(55, y + 2.0),
        5.0,
        1.0,
    );
    let Some(slots) = &definition.materia_slots else {
        return;
    };
    let categories = std::array::from_fn(|index| {
        contents
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|instance| catalog.materia(instance.instance.id()))
            .map(|definition| definition.category)
    });
    ctx.ui.equipment_materia_slots(
        ctx.art,
        ctx.commands,
        &mounted.exchange_characters_content,
        slots,
        &definition.materia_groups,
        &UiEquipmentMateriaGeometry {
            backing: UiRectHighRes::new(109, y as i16, 226, 24),
            socket_origin: UiPointHighRes::new(112, y),
            connector_origin: UiPointHighRes::new(100, y),
            slot_step: UiDeltaHighRes::new(28, 0),
        },
        &categories,
        5.0,
    );
}
