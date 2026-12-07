//! Materia active and retained-source cursor rendering lives here.

use super::MateriaMenuUi;
use crate::party::layers::PartyLayer;
use crate::party::materia::{layout, state::*};
use lifestream_ui::{animation::UiVisibilityAnimation, LifestreamUi, UiPointHighRes};

use bevy::prelude::*;
use lifestream_state::{EquipmentMateriaRow, FF7Memory};
use std::time::Duration;

/// Visible and hidden duration for a retained equipment-source cursor.
const RETAINED_CURSOR_PHASE: Duration = Duration::from_nanos(33_333_333);

/// Synchronizes the active hand and blinking retained-source hand.
pub(super) fn update(
    commands: &mut Commands,
    ui: &LifestreamUi,
    mounted: &MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
) {
    for cursor in [
        &mounted.cursor,
        &mounted.arrange_cursor,
        &mounted.ability_cursor,
        &mounted.trash_confirmation_cursor,
    ] {
        commands.entity(cursor.hand).insert(Visibility::Hidden);
    }
    match &state.focus {
        MateriaMenuFocus::Arrange { command } => {
            commands
                .entity(mounted.arrange_cursor.hand)
                .insert(Visibility::Inherited);
            ui.set_cursor_position(
                commands,
                &mounted.arrange_popup.surface,
                &mounted.arrange_cursor,
                UiPointHighRes::new(-30, 11.0 + command.row() as f32 * 26.0),
                5.0,
            );
        }
        MateriaMenuFocus::Abilities {
            family,
            selected,
            first_visible,
        } => {
            let columns = family.columns();
            let visible = selected.saturating_sub(*first_visible);
            let x = match family {
                MateriaAbilityFamily::Magic => -5.0 + (visible % columns) as f32 * 130.0,
                MateriaAbilityFamily::Summon => 50.0,
                MateriaAbilityFamily::Command => (visible % columns) as f32 * 200.0,
            };
            commands
                .entity(mounted.ability_cursor.hand)
                .insert(Visibility::Inherited);
            ui.set_cursor_position(
                commands,
                &mounted.ability_list.surface,
                &mounted.ability_cursor,
                UiPointHighRes::new(x, 17.0 + (visible / columns) as f32 * 34.0),
                5.0,
            );
        }
        MateriaMenuFocus::TrashConfirm { choice, .. } => {
            commands
                .entity(mounted.trash_confirmation_cursor.hand)
                .insert(Visibility::Inherited);
            ui.set_cursor_position(
                commands,
                &mounted.trash_confirmation.surface,
                &mounted.trash_confirmation_cursor,
                UiPointHighRes::new(53, 51.0 + choice.row() as f32 * 26.0),
                5.0,
            );
        }
        _ => {
            if let Some(point) = screen_point(state) {
                commands
                    .entity(mounted.cursor.hand)
                    .insert(Visibility::Inherited);
                ui.set_cursor_position(
                    commands,
                    &mounted.cursor_canvas,
                    &mounted.cursor,
                    point,
                    PartyLayer::MateriaCursor.z(),
                );
            }
        }
    }
    let source_point = match &state.focus {
        MateriaMenuFocus::Stock { slot, .. } => Some(layout::socket_cursor(
            usize::from(matches!(slot.row, EquipmentMateriaRow::Armor)),
            slot.index.index(),
        )),
        MateriaMenuFocus::Exchange(exchange) => exchange
            .source
            .as_ref()
            .and_then(|source| exchange_source_point(exchange, source, memory)),
        _ => None,
    };
    if let Some(point) = source_point {
        ui.set_cursor_position(
            commands,
            &mounted.cursor_canvas,
            &mounted.source_cursor,
            point,
            PartyLayer::SourceCursor.z(),
        );
        commands
            .entity(mounted.source_cursor.hand)
            .insert(Visibility::Inherited)
            .insert(UiVisibilityAnimation::blinking(RETAINED_CURSOR_PHASE));
    } else {
        commands
            .entity(mounted.source_cursor.hand)
            .remove::<UiVisibilityAnimation>()
            .insert(Visibility::Hidden);
    }
}

/// Returns the screen-local cursor point for a non-overlay focus.
fn screen_point(state: &MateriaMenuState) -> Option<UiPointHighRes> {
    Some(match &state.focus {
        MateriaMenuFocus::Sockets(slot) => layout::socket_cursor(
            usize::from(matches!(slot.row, EquipmentMateriaRow::Armor)),
            slot.index.index(),
        ),
        MateriaMenuFocus::Header(command) => layout::header_cursor(usize::from(matches!(
            command,
            MateriaHeaderCommand::Arrange
        ))),
        MateriaMenuFocus::Stock { .. } => layout::stock_cursor(
            state
                .stock
                .selected
                .saturating_sub(state.stock.first_visible)
                .min(9),
        ),
        MateriaMenuFocus::Trash {
            selected,
            first_visible,
        } => layout::stock_cursor(selected.saturating_sub(*first_visible).min(9)),
        MateriaMenuFocus::Arrange { .. }
        | MateriaMenuFocus::TrashConfirm { .. }
        | MateriaMenuFocus::Abilities { .. } => return None,
        MateriaMenuFocus::Check { selected } => UiPointHighRes::new(
            14.0 + (*selected / 4) as f32 * 73.0 + if *selected >= 4 { 13.0 } else { 0.0 },
            231.0 + (*selected % 4) as f32 * 26.0,
        ),
        MateriaMenuFocus::Exchange(exchange) => exchange_point(exchange),
    })
}

/// Returns the active Exchange cursor point in native menu pixels.
fn exchange_point(exchange: &MateriaExchangeState) -> UiPointHighRes {
    let character_row = exchange
        .character_index
        .saturating_sub(exchange.first_character) as f32;
    match &exchange.focus {
        MateriaExchangeFocus::Equipment => UiPointHighRes::new(
            72.0 + exchange.slot.index() as f32 * 28.0,
            139.0
                + usize::from(matches!(exchange.row, EquipmentMateriaRow::Armor)) as f32 * 26.0
                + character_row * 94.0,
        ),
        MateriaExchangeFocus::Stock => UiPointHighRes::new(
            362,
            120.0 + exchange.stock.saturating_sub(exchange.first_stock).min(9) as f32 * 36.0,
        ),
        MateriaExchangeFocus::RowOperation { operation } => UiPointHighRes::new(
            15,
            114.0 + operation.row() as f32 * 26.0 + character_row * 94.0,
        ),
    }
}

/// Returns a held Exchange source point when its character row is visible.
fn exchange_source_point(
    exchange: &MateriaExchangeState,
    source: &MateriaExchangeSource,
    memory: &FF7Memory,
) -> Option<UiPointHighRes> {
    let (character, operation, slot) = match source {
        MateriaExchangeSource::Slot(source) => (
            &source.character,
            usize::from(matches!(source.slot.row, EquipmentMateriaRow::Armor)),
            Some(source.slot.index.index()),
        ),
        MateriaExchangeSource::Row(source) => (
            &source.character,
            usize::from(matches!(source.row, EquipmentMateriaRow::Armor)) + 1,
            None,
        ),
        MateriaExchangeSource::Loadout(character) => (character, 0, None),
    };
    let row = memory
        .available_characters()
        .position(|candidate| &candidate == character)?
        .checked_sub(exchange.first_character)?;
    if row >= 4 {
        return None;
    }
    let row = row as f32;
    Some(if let Some(slot) = slot {
        UiPointHighRes::new(
            72.0 + slot as f32 * 28.0,
            139.0 + operation as f32 * 26.0 + row * 94.0,
        )
    } else {
        UiPointHighRes::new(15, 114.0 + operation as f32 * 26.0 + row * 94.0)
    })
}
