//! Materia Arrange, Trash, and discard-confirmation input lives here.

use super::outcome::MateriaInputOutcome;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::materia;

use bevy::prelude::*;
use lifestream_state::{EquipmentMateriaRow, MateriaSocketIndex, MateriaStockIndex};

use super::super::state::{
    MateriaArrangeCommand, MateriaExchangeFocus, MateriaExchangeState, MateriaHeaderCommand,
    MateriaMenuFocus, MateriaMenuState, MateriaTrashChoice,
};

/// Processes Arrange and destructive stock-management input.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut MateriaMenuState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    match &mut state.focus {
        MateriaMenuFocus::Arrange { command } => {
            if input.was_pressed_or_repeated(InputButton::Up) {
                *command = command.previous();
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Down) {
                *command = command.next();
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                state.focus = MateriaMenuFocus::Header(MateriaHeaderCommand::Arrange);
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                confirm_arrange(*command, state, memory, catalog, sounds)
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        MateriaMenuFocus::Trash {
            selected,
            first_visible,
        } => {
            if super::super::navigation::navigate_stock(input, selected, first_visible, sounds) {
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                state.focus = MateriaMenuFocus::Arrange {
                    command: MateriaArrangeCommand::Trash,
                };
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                // An empty slot and a kept materia cannot be trashed.
                if MateriaStockIndex::new(*selected)
                    .and_then(|index| memory.memory.party_materia(&index))
                    .is_none_or(|instance| {
                        catalog
                            .0
                            .materia(instance.id())
                            .is_some_and(|definition| definition.kept)
                    })
                {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    MateriaInputOutcome::Unchanged
                } else {
                    state.focus = MateriaMenuFocus::TrashConfirm {
                        selected: *selected,
                        choice: MateriaTrashChoice::Cancel,
                    };
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                    MateriaInputOutcome::Refresh
                }
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        MateriaMenuFocus::TrashConfirm { selected, choice } => {
            if input.was_pressed_or_repeated(InputButton::Up)
                || input.was_pressed_or_repeated(InputButton::Down)
            {
                *choice = choice.toggled();
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                if *choice == MateriaTrashChoice::Confirm {
                    if let Some(index) = MateriaStockIndex::new(*selected) {
                        let _ = memory.memory.discard_materia(&index);
                    }
                }
                state.focus = MateriaMenuFocus::Trash {
                    selected: *selected,
                    first_visible: selected.saturating_sub(9),
                };
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                state.focus = MateriaMenuFocus::Trash {
                    selected: *selected,
                    first_visible: selected.saturating_sub(9),
                };
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        _ => MateriaInputOutcome::Unchanged,
    }
}

/// Applies the selected Arrange popup command.
fn confirm_arrange(
    command: MateriaArrangeCommand,
    state: &mut MateriaMenuState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    match command {
        MateriaArrangeCommand::Arrange => {
            memory
                .memory
                .arrange_materia_stock(&catalog.materia_sort_order());
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
        MateriaArrangeCommand::Exchange => {
            let Some(slot) = MateriaSocketIndex::new(0) else {
                return MateriaInputOutcome::Unchanged;
            };
            state.focus = MateriaMenuFocus::Exchange(MateriaExchangeState {
                character_index: 0,
                first_character: 0,
                row: EquipmentMateriaRow::Weapon,
                slot,
                stock: 0,
                first_stock: 0,
                focus: MateriaExchangeFocus::Equipment,
                source: None,
            });
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
        MateriaArrangeCommand::RemoveAll => {
            if !materia::remove_all(&mut memory.memory, catalog, &state.party_slot) {
                sounds.write(PlaySound::menu(SoundEffect::Error));
                return MateriaInputOutcome::Unchanged;
            }
            sounds.write(PlaySound::menu(SoundEffect::EquipmentChanged));
        }
        MateriaArrangeCommand::Trash => {
            state.focus = MateriaMenuFocus::Trash {
                selected: 0,
                first_visible: 0,
            };
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
    }
    MateriaInputOutcome::Refresh
}
