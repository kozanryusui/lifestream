//! Exchange stock-destination input lives here.

use super::super::outcome::MateriaInputOutcome;
use crate::party::materia::{
    navigation::navigate_stock,
    state::{MateriaExchangeFocus, MateriaExchangeSource, MateriaExchangeState},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::materia;

use bevy::prelude::*;
use lifestream_state::MateriaStockIndex;

/// Processes an Exchange stock destination selector.
pub(super) fn handle(
    input: &PlayerInput,
    exchange: &mut MateriaExchangeState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    if navigate_stock(
        input,
        &mut exchange.stock,
        &mut exchange.first_stock,
        sounds,
    ) {
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        exchange.focus = MateriaExchangeFocus::Equipment;
        sounds.write(PlaySound::menu(SoundEffect::Back));
        return MateriaInputOutcome::Refresh;
    }
    if !input.was_pressed_or_repeated(InputButton::Ok) {
        return MateriaInputOutcome::Unchanged;
    }
    let Some(source) = exchange.source.take() else {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    let MateriaExchangeSource::Slot(source_slot) = source else {
        exchange.source = Some(source);
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    let Some(stock) = MateriaStockIndex::new(exchange.stock) else {
        exchange.source = Some(MateriaExchangeSource::Slot(source_slot));
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    if materia::swap_character_stock(&mut memory.memory, catalog, &source_slot, &stock) {
        exchange.focus = MateriaExchangeFocus::Equipment;
        MateriaInputOutcome::Refresh
    } else {
        exchange.source = Some(MateriaExchangeSource::Slot(source_slot));
        sounds.write(PlaySound::menu(SoundEffect::Error));
        MateriaInputOutcome::Unchanged
    }
}
