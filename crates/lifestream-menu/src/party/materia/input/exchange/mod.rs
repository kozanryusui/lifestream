//! Materia Exchange focus dispatch lives here.

mod equipment;
mod row;
mod stock;

use super::outcome::MateriaInputOutcome;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;

use bevy::prelude::*;

use super::super::state::{MateriaExchangeFocus, MateriaMenuFocus, MateriaMenuState};

/// Processes the active Exchange focus.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut MateriaMenuState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    let MateriaMenuFocus::Exchange(exchange) = &mut state.focus else {
        return MateriaInputOutcome::Unchanged;
    };
    let characters: Vec<_> = memory.memory.available_characters().collect();
    match exchange.focus.clone() {
        MateriaExchangeFocus::Equipment => {
            equipment::handle(input, exchange, &characters, memory, catalog, sounds)
        }
        MateriaExchangeFocus::Stock => stock::handle(input, exchange, memory, catalog, sounds),
        MateriaExchangeFocus::RowOperation { operation } => row::handle(
            input,
            exchange,
            operation,
            &characters,
            memory,
            catalog,
            sounds,
        ),
    }
}

/// Moves the Exchange selector to the preceding available character.
pub(super) fn previous_character(exchange: &mut super::super::state::MateriaExchangeState) -> bool {
    if exchange.character_index == 0 {
        return false;
    }
    exchange.character_index = exchange.character_index.saturating_sub(1);
    if exchange.character_index < exchange.first_character {
        exchange.first_character = exchange.character_index;
    }
    true
}

/// Moves the Exchange selector to the following available character.
pub(super) fn next_character(
    exchange: &mut super::super::state::MateriaExchangeState,
    character_count: usize,
) -> bool {
    let next = exchange.character_index.saturating_add(1);
    if next >= character_count {
        return false;
    }
    exchange.character_index = next;
    if exchange.character_index >= exchange.first_character.saturating_add(4) {
        exchange.first_character = exchange.character_index.saturating_sub(3);
    }
    true
}
