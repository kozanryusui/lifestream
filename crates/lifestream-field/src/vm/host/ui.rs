//! Applies the UI commands of field scripts to dialog, clock, menu and input owners.
//!
//! Supported menus keep the script's wait until their lifecycle signals
//! completion. Memory operations complete after their game-memory changes.
//! Unsupported requests complete at once so the script does not block.

use crate::simulation::{FieldSimulation, MenuMemoryOperation};
use crate::ui::{FieldCreditsRequest, FieldMenuRequest, FieldTutorialRequest};
use crate::vm::FieldMasterMateriaCheck;
use crate::{helpers::FieldHelperScriptSuppressionMessage, input::FieldInputStatus};
use lifestream_app::game::{cloud_loadout, GameMemory};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::rules::{equipment, materia};
use lifestream_ui::dialog::DialogHost;

use bevy::{
    ecs::{message::MessageWriter, system::SystemParam},
    prelude::*,
};
use lifestream_types::MenuType;
use lifestream_vm_field::{UiCommand, VmSignal, WindowSpecialType};
use log::{info, warn};
use std::mem;

/// Groups the dialog host and the message writers of the UI commands.
#[derive(SystemParam)]
pub(super) struct FieldUiCommandWriters<'w> {
    /// Dialog slots that window commands change synchronously.
    dialogs: ResMut<'w, DialogHost>,
    /// Writer for scripted menu requests.
    menu: MessageWriter<'w, FieldMenuRequest>,
    /// Writer for tutorial requests.
    tutorials: MessageWriter<'w, FieldTutorialRequest>,
    /// Writer for the ending credits request.
    credits: MessageWriter<'w, FieldCreditsRequest>,
    /// Writer for player marker suppression.
    helper_suppression: MessageWriter<'w, FieldHelperScriptSuppressionMessage>,
}

/// Applies a UI command of a field script.
///
/// Supported menus emit [`FieldMenuRequest`] and leave completion to the menu
/// lifecycle. Memory operations wait in [`FieldSimulation`] until
/// [`field_vm_apply_memory_menus`] changes game memory after the tick.
/// Unsupported menus complete at once.
pub(super) fn apply(
    command: &UiCommand,
    simulation: &mut FieldSimulation,
    input_status: &mut FieldInputStatus,
    writers: &mut FieldUiCommandWriters,
) {
    match command {
        UiCommand::CreateWindow { window, x, y, w, h }
        | UiCommand::ResizeWindowSync { window, x, y, w, h } => {
            writers.dialogs.place(window, *x, *y, *w, *h);
        }
        UiCommand::CloseWindow { window } => writers.dialogs.close(window),
        UiCommand::MoveWindowRaw { window, x, y } => writers.dialogs.move_by(window, *x, *y),
        UiCommand::SetWindowMode {
            window,
            mode,
            interactable,
        } => writers.dialogs.set_mode(window, *mode, *interactable),
        UiCommand::ShowMessage { window, text } => {
            writers.dialogs.show(window, text.clone(), None);
        }
        UiCommand::ShowAsk {
            window,
            text,
            first,
            last,
        } => writers
            .dialogs
            .show(window, text.clone(), Some([*first, *last])),
        UiCommand::RestoreWindow { window } => writers.dialogs.restore(window),
        UiCommand::ResetWindows => writers.dialogs.request_reset(),
        UiCommand::SetWindowSpecial {
            window,
            special_type,
            x,
            y,
        } => {
            // A window shows at most one special; a new type replaces the old one.
            match special_type {
                WindowSpecialType::None => {
                    writers.dialogs.clear_clock(window);
                    writers.dialogs.hide_number(window);
                }
                WindowSpecialType::Clock => {
                    writers.dialogs.hide_number(window);
                    writers.dialogs.show_clock(window, *x, *y);
                }
                WindowSpecialType::Numeric => {
                    writers.dialogs.clear_clock(window);
                    writers.dialogs.show_number(window, *x, *y);
                }
            }
        }
        UiCommand::OpenMenu { menu_type } => match menu_type {
            MenuType::StoreCloudLoadout => {
                simulation.memory_menus.push(MenuMemoryOperation::Store);
            }
            MenuType::RestoreCloudLoadout => {
                simulation.memory_menus.push(MenuMemoryOperation::Restore);
            }
            MenuType::ApplyBikeHpRatios => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::ApplyBikeHpRatios);
            }
            MenuType::UnequipCharacterLoadout { character } => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::ReturnCharacterLoadout {
                        character: *character,
                    });
            }
            MenuType::YuffieMateriaSteal => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::StealMateria);
            }
            MenuType::YuffieMateriaRestore => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::ReturnStolenMateria);
            }
            MenuType::CheckMasteredMateria { materia_type } => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::CheckMateriaSet { set: *materia_type });
            }
            MenuType::CacheActiveCharacterLevels => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::CachePartyLevels);
            }
            MenuType::GiveMasterMateria { materia_type } => {
                simulation
                    .memory_menus
                    .push(MenuMemoryOperation::ExchangeMateriaSet { set: *materia_type });
            }
            MenuType::MainMenu => {
                // Field input stays captured until the field resumes, as
                // after a Menu press.
                input_status.capture_for_party_menu();
                writers.menu.write(FieldMenuRequest {
                    menu_type: menu_type.clone(),
                });
            }
            // The credits replace the field; the waiting script does not resume.
            MenuType::Credits => {
                writers.credits.write(FieldCreditsRequest);
            }
            MenuType::NameEntry { .. }
            | MenuType::Shop { .. }
            | MenuType::Save
            | MenuType::PartySelect { .. } => {
                input_status.capture_for_script_menu();
                writers.menu.write(FieldMenuRequest {
                    menu_type: menu_type.clone(),
                });
            }
            _ => {
                info!("Completing unsupported field menu command: {:?}", menu_type);
                simulation.signal(VmSignal::MenuComplete);
            }
        },
        UiCommand::SetPlayerMarkerSuppressed { suppressed } => {
            writers
                .helper_suppression
                .write(FieldHelperScriptSuppressionMessage {
                    suppressed: *suppressed,
                });
        }
        UiCommand::SetMenuState { enabled } => {
            input_status.set_player_menu_enabled(*enabled);
        }
        UiCommand::ShowTutorial { map, tutorial_id } => {
            writers.tutorials.write(FieldTutorialRequest {
                map: *map,
                id: *tutorial_id,
            });
        }
        UiCommand::SetWindowNumber {
            window,
            value,
            digits,
        } => writers.dialogs.set_number(window, *value, *digits),
        UiCommand::SetWindowHeight { .. } | UiCommand::SetWindowColor { .. } => {
            info!("Ignored field UI command: {:?}", command);
        }
    }
}

/// Applies the memory menu requests of the tick or of the init replay to game memory.
///
/// Runs after the VM tick and after the init replay; each request then
/// completes the script's menu wait. Set checks count materia as
/// [`FieldMasterMateriaCheck`] selects.
pub(crate) fn field_vm_apply_memory_menus(
    mut simulation: ResMut<FieldSimulation>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    master_check: Res<FieldMasterMateriaCheck>,
) {
    for operation in mem::take(&mut simulation.memory_menus) {
        match operation {
            MenuMemoryOperation::Store => cloud_loadout::store(&mut memory, &catalog),
            MenuMemoryOperation::Restore => {
                if !cloud_loadout::restore(&mut memory, &catalog) {
                    warn!("Cloud loadout restore requested without a pending capture");
                }
            }
            MenuMemoryOperation::ApplyBikeHpRatios => memory.memory.apply_bike_hp_ratios(),
            MenuMemoryOperation::ReturnCharacterLoadout { character } => {
                let character = memory.memory.seat(character);
                if !equipment::return_character_materia_and_accessory(
                    &mut memory.memory,
                    &catalog,
                    &character,
                ) {
                    warn!("Loadout return requested for {character:?} without a character record");
                }
            }
            MenuMemoryOperation::StealMateria => {
                materia::steal_for_yuffie(&mut memory.memory, &catalog)
            }
            MenuMemoryOperation::ReturnStolenMateria => {
                materia::return_stolen(&mut memory.memory, &catalog)
            }
            MenuMemoryOperation::CheckMateriaSet { set } => match &*master_check {
                FieldMasterMateriaCheck::Received(received) => {
                    materia::check_owned_set(&mut memory.memory, &set, received)
                }
                FieldMasterMateriaCheck::Mastered => materia::check_set(&mut memory.memory, &set),
            },
            MenuMemoryOperation::CachePartyLevels => memory.memory.cache_party_levels(),
            MenuMemoryOperation::ExchangeMateriaSet { set } => {
                materia::exchange_set(&mut memory.memory, &catalog, &set)
            }
        }
        simulation.signal(VmSignal::MenuComplete);
    }
}
