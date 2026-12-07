//! Party top-menu input dispatch consumes uncapped paused-field input and mutates selector or Order state.
use super::{
    command::{adjacent_command, PARTY_MENU_COMMANDS},
    context::PartyMenuContext,
    cursor::update_cursors,
    helpers::wrap_index,
    panel_animation, quit,
    render::{refresh_party_rows, PartyMainUi},
    state::{
        party_slot_at, MainPhase, PartyDestination, PartyMainState, PartyMenuFocus,
        PartyTransitionPhase, QuitChoice,
    },
    transition,
};
use crate::actions::{PartyMenuAction, PartyMenuActions};
use crate::art::{MenuArt, MenuContext};
use crate::input::MenuInput;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

use bevy::{ecs::message::MessageWriter, prelude::*};
use lifestream_state::{PartyMenuCommand, PartyMenuStatus};

/// Advances party-menu input after opening animation completion.
pub(super) fn party_handle_input(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
    mut quit_requests: quit::QuitRequests,
    (bindings, mut actions): (Res<PartyMenuActions>, MessageWriter<PartyMenuAction>),
) {
    let Some(main) = menu.main_input() else {
        return;
    };
    // Plugin actions start only from the command list of the idle menu.
    if main.state.focus == PartyMenuFocus::Commands
        && main.state.phase == MainPhase::Interactive
        && *main.transition == PartyTransitionPhase::Idle
    {
        if let Some(binding) = bindings
            .0
            .iter()
            .find(|binding| input.was_pressed(binding.button))
        {
            sounds.write(PlaySound::menu(SoundEffect::Confirm));
            actions.write(PartyMenuAction(binding.id));
            return;
        }
    }
    if quit::handle(
        &mut commands,
        &input,
        main.state,
        main.ui,
        &memory.memory,
        &mut ui,
        &mut sounds,
        &mut quit_requests,
    ) {
        return;
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        cancel(&mut commands, main.state, main.ui, &ui, &mut sounds);
    } else if input.was_pressed_or_repeated(InputButton::Ok) {
        confirm(
            &art,
            &mut commands,
            main.transition,
            main.state,
            main.ui,
            &mut memory,
            &catalog,
            &mut ui,
            &mut sounds,
        );
    } else if navigate(&input, main.state, &memory.memory) {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    } else {
        return;
    }
    if *main.transition == PartyTransitionPhase::Idle && main.state.phase == MainPhase::Interactive
    {
        update_cursors(&mut commands, &ui, main.state, main.ui);
        if matches!(main.state.focus, PartyMenuFocus::Quit { .. }) {
            quit::refresh(&mut commands, &mut ui, main.ui, main.state, &memory.memory);
        }
    }
}

/// Moves the selector within the active focus mode.
fn navigate(
    input: &MenuInput,
    state: &mut PartyMainState,
    memory: &lifestream_state::FF7Memory,
) -> bool {
    let direction = if input.was_pressed_or_repeated(InputButton::Up) {
        -1isize
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        1isize
    } else {
        return false;
    };
    match state.focus {
        PartyMenuFocus::Quit { .. } => false,
        PartyMenuFocus::Commands => {
            for _ in &PARTY_MENU_COMMANDS {
                let Some(command) = adjacent_command(&state.selected_command, direction > 0) else {
                    return false;
                };
                state.selected_command = *command;
                // Tutorial programs count every authored command row, including
                // hidden PHS. Physical navigation keeps skipping blank rows.
                if input.includes_hidden_rows()
                    || memory.menu_status(&state.selected_command) != PartyMenuStatus::Hidden
                {
                    return true;
                }
            }
            false
        }
        PartyMenuFocus::PartyTarget { .. } | PartyMenuFocus::Order { .. } => {
            for _ in 0..3 {
                state.party_index = wrap_index(state.party_index, direction, 3);
                if memory
                    .active_party_character(&party_slot_at(state.party_index))
                    .is_some()
                {
                    return true;
                }
            }
            false
        }
    }
}

/// Applies confirmation according to the current focus.
fn confirm(
    art: &MenuArt,
    commands: &mut Commands,
    transition: &mut PartyTransitionPhase,
    state: &mut PartyMainState,
    mounted: &mut PartyMainUi,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    ui: &mut LifestreamUi,
    sounds: &mut MessageWriter<PlaySound>,
) {
    match state.focus.clone() {
        PartyMenuFocus::Quit { .. } => {}
        PartyMenuFocus::Commands => {
            if matches!(
                state.selected_command,
                PartyMenuCommand::Phs
                    | PartyMenuCommand::Item
                    | PartyMenuCommand::Config
                    | PartyMenuCommand::Save
            ) && memory.memory.menu_status(&state.selected_command) == PartyMenuStatus::Enabled
            {
                sounds.write(PlaySound::menu(
                    if state.selected_command == PartyMenuCommand::Phs {
                        SoundEffect::PhsConfirm
                    } else {
                        SoundEffect::Cursor
                    },
                ));
                transition::start_to_submenu(
                    commands,
                    ui,
                    transition,
                    mounted,
                    &memory.memory,
                    &state.selected_command,
                    if state.selected_command == PartyMenuCommand::Item {
                        PartyDestination::Item
                    } else if state.selected_command == PartyMenuCommand::Config {
                        PartyDestination::Config
                    } else if state.selected_command == PartyMenuCommand::Save {
                        PartyDestination::Save
                    } else {
                        PartyDestination::Phs
                    },
                );
            } else {
                confirm_command(state, &memory.memory, sounds);
            }
        }
        PartyMenuFocus::PartyTarget { command } => {
            let slot = party_slot_at(state.party_index);
            if memory.memory.active_party_character(&slot).is_none() {
                sounds.write(PlaySound::menu(SoundEffect::Error));
            } else {
                let destination = match command {
                    PartyMenuCommand::Magic => PartyDestination::Magic { party_slot: slot },
                    PartyMenuCommand::Equip => PartyDestination::Equip { party_slot: slot },
                    PartyMenuCommand::Materia => PartyDestination::Materia { party_slot: slot },
                    PartyMenuCommand::Status => PartyDestination::Status { party_slot: slot },
                    PartyMenuCommand::Limit => PartyDestination::Limit { party_slot: slot },
                    _ => return,
                };
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                transition::start_to_submenu(
                    commands,
                    ui,
                    transition,
                    mounted,
                    &memory.memory,
                    &state.selected_command,
                    destination,
                );
            }
        }
        PartyMenuFocus::Order { source } => {
            let destination = party_slot_at(state.party_index);
            let applied = if let Some(source) = source {
                if source == destination {
                    memory.memory.toggle_active_party_row(&destination)
                } else {
                    memory.memory.swap_active_party_slots(&source, &destination)
                }
            } else if memory.memory.active_party_character(&destination).is_some() {
                state.focus = PartyMenuFocus::Order {
                    source: Some(destination),
                };
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                return;
            } else {
                sounds.write(PlaySound::menu(SoundEffect::Error));
                return;
            };
            match applied {
                lifestream_state::PartyMutationResult::Applied => {
                    state.focus = PartyMenuFocus::Order { source: None };
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                    refresh_party_rows(
                        &mut MenuContext { art, commands, ui },
                        mounted,
                        &memory.memory,
                        catalog,
                    );
                }
                lifestream_state::PartyMutationResult::EmptySlot => {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                }
            }
        }
    }
}

/// Confirms a top-level command or changes focus.
fn confirm_command(
    state: &mut PartyMainState,
    memory: &lifestream_state::FF7Memory,
    sounds: &mut MessageWriter<PlaySound>,
) {
    let command = state.selected_command;
    if memory.menu_status(&command) != PartyMenuStatus::Enabled {
        return;
    }
    match command {
        PartyMenuCommand::Magic
        | PartyMenuCommand::Materia
        | PartyMenuCommand::Equip
        | PartyMenuCommand::Status
        | PartyMenuCommand::Limit => {
            state.focus = PartyMenuFocus::PartyTarget { command };
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
        PartyMenuCommand::Order => {
            state.focus = PartyMenuFocus::Order { source: None };
        }
        PartyMenuCommand::Quit => {
            state.focus = PartyMenuFocus::Quit {
                choice: QuitChoice::No,
            };
        }
        PartyMenuCommand::Item
        | PartyMenuCommand::Config
        | PartyMenuCommand::Phs
        | PartyMenuCommand::Save => {}
    }
}

/// Applies Cancel at the current focus depth.
fn cancel(
    commands: &mut Commands,
    state: &mut PartyMainState,
    mounted: &PartyMainUi,
    ui: &LifestreamUi,
    sounds: &mut MessageWriter<PlaySound>,
) {
    sounds.write(PlaySound::menu(SoundEffect::Back));
    match &state.focus {
        PartyMenuFocus::Quit { .. } => state.focus = PartyMenuFocus::Commands,
        PartyMenuFocus::Commands => {
            state.phase = MainPhase::Closing { remaining: 4 };
            panel_animation::start(commands, ui, mounted, true);
        }
        PartyMenuFocus::PartyTarget { .. } => state.focus = PartyMenuFocus::Commands,
        PartyMenuFocus::Order { source: Some(_) } => {
            state.focus = PartyMenuFocus::Order { source: None };
        }
        PartyMenuFocus::Order { source: None } => state.focus = PartyMenuFocus::Commands,
    }
}
