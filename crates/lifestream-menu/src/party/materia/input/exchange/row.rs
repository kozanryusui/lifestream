//! Exchange row-operation input lives here.

use super::super::outcome::MateriaInputOutcome;
use crate::party::materia::state::{
    MateriaExchangeFocus, MateriaExchangeRowOperation, MateriaExchangeSource, MateriaExchangeState,
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::materia::exchange::{exchange_loadouts, exchange_rows};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::{CharacterMateriaRow, EquipmentMateriaRow};

/// Processes whole-loadout and equipment-row selectors.
pub(super) fn handle(
    input: &PlayerInput,
    exchange: &mut MateriaExchangeState,
    operation: MateriaExchangeRowOperation,
    characters: &[CharacterId],
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    if input.was_pressed_or_repeated(InputButton::Up) {
        if let Some(previous) = operation.previous() {
            exchange.focus = MateriaExchangeFocus::RowOperation {
                operation: previous,
            };
        } else if super::previous_character(exchange) {
            exchange.focus = MateriaExchangeFocus::RowOperation {
                operation: MateriaExchangeRowOperation::Armor,
            };
        } else {
            return MateriaInputOutcome::Unchanged;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Down) {
        if let Some(next) = operation.next() {
            exchange.focus = MateriaExchangeFocus::RowOperation { operation: next };
        } else if super::next_character(exchange, characters.len()) {
            exchange.focus = MateriaExchangeFocus::RowOperation {
                operation: MateriaExchangeRowOperation::Loadout,
            };
        } else {
            return MateriaInputOutcome::Unchanged;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Right) {
        exchange.row = match operation {
            MateriaExchangeRowOperation::Loadout => return MateriaInputOutcome::Unchanged,
            MateriaExchangeRowOperation::Weapon => EquipmentMateriaRow::Weapon,
            MateriaExchangeRowOperation::Armor => EquipmentMateriaRow::Armor,
        };
        exchange.focus = MateriaExchangeFocus::Equipment;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        if exchange.source.take().is_none() {
            return MateriaInputOutcome::CloseExchange;
        }
        sounds.write(PlaySound::menu(SoundEffect::Back));
        return MateriaInputOutcome::Refresh;
    }
    if !input.was_pressed_or_repeated(InputButton::Ok) {
        return MateriaInputOutcome::Unchanged;
    }
    let Some(character) = characters.get(exchange.character_index).cloned() else {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    let destination = selection(character, &operation);
    let Some(source) = exchange.source.take() else {
        exchange.source = Some(destination);
        return MateriaInputOutcome::Refresh;
    };
    let applied = match (&source, &destination) {
        (MateriaExchangeSource::Row(source), MateriaExchangeSource::Row(destination)) => {
            exchange_rows(&mut memory.memory, catalog, source, destination)
        }
        (MateriaExchangeSource::Loadout(source), MateriaExchangeSource::Loadout(destination)) => {
            exchange_loadouts(&mut memory.memory, catalog, source, destination)
        }
        _ => false,
    };
    if applied {
        MateriaInputOutcome::Refresh
    } else {
        exchange.source = Some(source);
        sounds.write(PlaySound::menu(SoundEffect::Error));
        MateriaInputOutcome::Unchanged
    }
}

/// Returns a typed row or loadout selection.
fn selection(
    character: CharacterId,
    operation: &MateriaExchangeRowOperation,
) -> MateriaExchangeSource {
    match operation {
        MateriaExchangeRowOperation::Loadout => MateriaExchangeSource::Loadout(character),
        MateriaExchangeRowOperation::Weapon => MateriaExchangeSource::Row(CharacterMateriaRow {
            character,
            row: EquipmentMateriaRow::Weapon,
        }),
        MateriaExchangeRowOperation::Armor => MateriaExchangeSource::Row(CharacterMateriaRow {
            character,
            row: EquipmentMateriaRow::Armor,
        }),
    }
}
