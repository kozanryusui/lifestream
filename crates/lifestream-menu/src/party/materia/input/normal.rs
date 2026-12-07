//! Materia socket, header-command, and stock input lives here.

use super::outcome::MateriaInputOutcome;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::materia;

use bevy::prelude::*;
use lifestream_state::{
    EquipmentMateriaRow, EquipmentMateriaSlot, MateriaSocketIndex, MateriaStockIndex,
};

use super::super::state::{
    MateriaArrangeCommand, MateriaHeaderCommand, MateriaMenuFocus, MateriaMenuState,
};

/// Processes normal Materia screen focus input.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut MateriaMenuState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    match &mut state.focus {
        MateriaMenuFocus::Sockets(slot) => {
            state.equipment_row = slot.row;
            if input.was_pressed_or_repeated(InputButton::Left) {
                if slot.index.index() == 0 {
                    state.focus = MateriaMenuFocus::Header(match slot.row {
                        EquipmentMateriaRow::Weapon => MateriaHeaderCommand::Check,
                        EquipmentMateriaRow::Armor => MateriaHeaderCommand::Arrange,
                    });
                } else if let Some(index) =
                    MateriaSocketIndex::new(slot.index.index().saturating_sub(1))
                {
                    slot.index = index;
                }
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Right) {
                let Some(index) = MateriaSocketIndex::new((slot.index.index() + 1).min(7)) else {
                    return MateriaInputOutcome::Unchanged;
                };
                slot.index = index;
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Up)
                || input.was_pressed_or_repeated(InputButton::Down)
            {
                slot.row = toggle_row(&slot.row);
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                open_stock(state, memory, catalog, sounds)
            } else if input.was_pressed_or_repeated(InputButton::Menu) {
                let slot = slot.clone();
                if materia::remove_socket(&mut memory.memory, catalog, &state.party_slot, &slot) {
                    sounds.write(PlaySound::menu(SoundEffect::EquipmentChanged));
                    MateriaInputOutcome::Refresh
                } else {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    MateriaInputOutcome::Unchanged
                }
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::ToMain
            } else if input.was_pressed_or_repeated(InputButton::Switch) {
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::ToEquip
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        MateriaMenuFocus::Header(command) => {
            if input.was_pressed_or_repeated(InputButton::Up)
                || input.was_pressed_or_repeated(InputButton::Down)
            {
                *command = match command {
                    MateriaHeaderCommand::Check => MateriaHeaderCommand::Arrange,
                    MateriaHeaderCommand::Arrange => MateriaHeaderCommand::Check,
                };
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Right) {
                let Some(index) = MateriaSocketIndex::new(0) else {
                    return MateriaInputOutcome::Unchanged;
                };
                state.focus = MateriaMenuFocus::Sockets(EquipmentMateriaSlot {
                    row: state.equipment_row,
                    index,
                });
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                let Some(index) = MateriaSocketIndex::new(0) else {
                    return MateriaInputOutcome::Unchanged;
                };
                state.focus = MateriaMenuFocus::Sockets(EquipmentMateriaSlot {
                    row: state.equipment_row,
                    index,
                });
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                if *command == MateriaHeaderCommand::Arrange && memory.memory.is_materia_locked() {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    MateriaInputOutcome::Unchanged
                } else {
                    state.focus = match command {
                        MateriaHeaderCommand::Check => MateriaMenuFocus::Check { selected: 0 },
                        MateriaHeaderCommand::Arrange => MateriaMenuFocus::Arrange {
                            command: MateriaArrangeCommand::Arrange,
                        },
                    };
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                    MateriaInputOutcome::Refresh
                }
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        MateriaMenuFocus::Stock { slot } => {
            if super::super::navigation::navigate_stock(
                input,
                &mut state.stock.selected,
                &mut state.stock.first_visible,
                sounds,
            ) {
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                state.focus = MateriaMenuFocus::Sockets(slot.clone());
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                let Some(stock) = MateriaStockIndex::new(state.stock.selected) else {
                    return MateriaInputOutcome::Unchanged;
                };
                if materia::swap_stock(&mut memory.memory, catalog, &state.party_slot, slot, &stock)
                {
                    state.focus = MateriaMenuFocus::Sockets(slot.clone());
                    sounds.write(PlaySound::menu(SoundEffect::EquipmentChanged));
                    MateriaInputOutcome::Refresh
                } else {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    MateriaInputOutcome::Unchanged
                }
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        _ => MateriaInputOutcome::Unchanged,
    }
}

/// Opens stock selection for a valid equipment materia position.
fn open_stock(
    state: &mut MateriaMenuState,
    memory: &GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    let MateriaMenuFocus::Sockets(slot) = &state.focus else {
        return MateriaInputOutcome::Unchanged;
    };
    let allowed = materia::capacity(&memory.memory, catalog, &state.party_slot, &slot.row)
        .is_some_and(|capacity| capacity.retains(slot.index.index()))
        && !memory.memory.is_materia_locked();
    if !allowed {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return MateriaInputOutcome::Unchanged;
    }
    state.focus = MateriaMenuFocus::Stock { slot: slot.clone() };
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    MateriaInputOutcome::Refresh
}

/// Returns the opposite equipment materia row.
fn toggle_row(row: &EquipmentMateriaRow) -> EquipmentMateriaRow {
    match row {
        EquipmentMateriaRow::Weapon => EquipmentMateriaRow::Armor,
        EquipmentMateriaRow::Armor => EquipmentMateriaRow::Weapon,
    }
}
