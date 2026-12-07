//! Exchange equipment-position input lives here.

use super::super::outcome::MateriaInputOutcome;
use crate::party::materia::state::{
    MateriaExchangeFocus, MateriaExchangeRowOperation, MateriaExchangeSource, MateriaExchangeState,
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::materia::{self, character_capacity, exchange::exchange_slots};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::{
    CharacterMateriaSlot, EquipmentMateriaRow, EquipmentMateriaSlot, MateriaSocketIndex,
};

/// Processes an Exchange equipment-position selector.
pub(super) fn handle(
    input: &PlayerInput,
    exchange: &mut MateriaExchangeState,
    characters: &[CharacterId],
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    if input.was_pressed_or_repeated(InputButton::Up) {
        let moved = match exchange.row {
            EquipmentMateriaRow::Armor => {
                exchange.row = EquipmentMateriaRow::Weapon;
                true
            }
            EquipmentMateriaRow::Weapon => {
                if super::previous_character(exchange) {
                    exchange.row = EquipmentMateriaRow::Armor;
                    true
                } else {
                    false
                }
            }
        };
        if !moved {
            return MateriaInputOutcome::Unchanged;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Down) {
        let moved = match exchange.row {
            EquipmentMateriaRow::Weapon => {
                exchange.row = EquipmentMateriaRow::Armor;
                true
            }
            EquipmentMateriaRow::Armor => {
                if super::next_character(exchange, characters.len()) {
                    exchange.row = EquipmentMateriaRow::Weapon;
                    true
                } else {
                    false
                }
            }
        };
        if !moved {
            return MateriaInputOutcome::Unchanged;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Left) {
        if exchange.slot.index() == 0 {
            exchange.focus = MateriaExchangeFocus::RowOperation {
                operation: match exchange.row {
                    EquipmentMateriaRow::Weapon => MateriaExchangeRowOperation::Weapon,
                    EquipmentMateriaRow::Armor => MateriaExchangeRowOperation::Armor,
                },
            };
        } else if let Some(slot) = MateriaSocketIndex::new(exchange.slot.index().saturating_sub(1))
        {
            exchange.slot = slot;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Right) {
        if exchange.slot.index() == 7 && exchange.source.is_some() {
            exchange.focus = MateriaExchangeFocus::Stock;
        } else if exchange.slot.index() == 7 {
            return MateriaInputOutcome::Unchanged;
        } else if let Some(slot) = MateriaSocketIndex::new(exchange.slot.index() + 1) {
            exchange.slot = slot;
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    }
    if input.was_pressed_or_repeated(InputButton::Ok) {
        return confirm(exchange, characters, memory, catalog, sounds);
    }
    if input.was_pressed_or_repeated(InputButton::Menu) {
        let Some(destination) = selected_slot(exchange, characters) else {
            sounds.write(PlaySound::menu(SoundEffect::Error));
            return MateriaInputOutcome::Unchanged;
        };
        if materia::remove_character_socket(&mut memory.memory, catalog, &destination) {
            sounds.write(PlaySound::menu(SoundEffect::EquipmentChanged));
            return MateriaInputOutcome::Refresh;
        }
        sounds.write(PlaySound::menu(SoundEffect::Error));
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        if exchange.source.take().is_none() {
            return MateriaInputOutcome::CloseExchange;
        }
        sounds.write(PlaySound::menu(SoundEffect::Back));
        return MateriaInputOutcome::Refresh;
    }
    MateriaInputOutcome::Unchanged
}

/// Selects or swaps the current equipment position.
fn confirm(
    exchange: &mut MateriaExchangeState,
    characters: &[CharacterId],
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    let Some(destination) = selected_slot(exchange, characters) else {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    let Some(destination_capacity) = character_capacity(
        &memory.memory,
        catalog,
        &destination.character,
        &destination.slot.row,
    ) else {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    if !destination_capacity.retains(destination.slot.index.index()) {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    }
    let Some(source) = exchange.source.take() else {
        exchange.source = Some(MateriaExchangeSource::Slot(destination));
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return MateriaInputOutcome::Refresh;
    };
    let MateriaExchangeSource::Slot(source_slot) = source else {
        exchange.source = Some(source);
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    };
    if exchange_slots(&mut memory.memory, catalog, &source_slot, &destination) {
        MateriaInputOutcome::Refresh
    } else {
        exchange.source = Some(MateriaExchangeSource::Slot(source_slot));
        sounds.write(PlaySound::menu(SoundEffect::Error));
        MateriaInputOutcome::Unchanged
    }
}

/// Returns the current typed Exchange equipment position.
fn selected_slot(
    exchange: &MateriaExchangeState,
    characters: &[CharacterId],
) -> Option<CharacterMateriaSlot> {
    Some(CharacterMateriaSlot {
        character: *characters.get(exchange.character_index)?,
        slot: EquipmentMateriaSlot {
            row: exchange.row,
            index: exchange.slot,
        },
    })
}
