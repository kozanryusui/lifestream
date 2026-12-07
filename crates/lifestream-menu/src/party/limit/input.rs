//! Limit input and transient-message advancement run while the field is paused.
//!
//! Parent transitions gate the screen. Messages consume input until they close;
//! all other input changes selectors or invokes the checked memory transaction.

use super::{
    actions, message, render,
    state::{LimitCommand, LimitFocus, LimitMenuState},
};
use crate::art::{MenuArt, MenuContext};
use crate::input::MenuInput;
use crate::party::{context::PartyMenuContext, helpers::cycle_party_slot, transition};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::character_state::CharacterState;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_formats::LimitLevel;
use lifestream_state::FF7Memory;

/// Advances Limit input after the parent transition and refreshes changed content.
pub(super) fn handle(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    time: Res<Time<Real>>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(limit) = menu.limit_input() else {
        return;
    };
    if limit.state.message_seconds.is_some() {
        message::advance(
            &mut commands,
            &mut ui,
            limit.ui,
            limit.state,
            &input,
            time.delta_secs(),
        );
        return;
    }
    let cancel = input.was_pressed_or_repeated(InputButton::Cancel);
    let confirm = input.was_pressed_or_repeated(InputButton::Ok);
    let sound = if cancel {
        if limit.state.focus == LimitFocus::Root {
            sounds.write(PlaySound::menu(SoundEffect::Back));
            transition::start_to_main(
                &mut commands,
                &mut ui,
                limit.transition,
                &limit.ui.screen,
                &limit.ui.command,
            );
            return;
        }
        actions::cancel(limit.state)
    } else if confirm {
        actions::confirm(limit.state, &mut memory.memory, &catalog)
    } else if navigate(&input, limit.state, &memory.memory, &catalog) {
        Some(SoundEffect::Cursor)
    } else {
        return;
    };
    if let Some(sound) = sound {
        sounds.write(PlaySound::menu(sound));
    }
    render::refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        limit.ui,
        limit.state,
        &memory.memory,
        &catalog,
    );
    if limit.state.message_seconds.is_some() {
        message::advance(&mut commands, &mut ui, limit.ui, limit.state, &input, 0.0);
    }
}

/// Moves wrapping selectors and cycles occupied party slots at the root.
fn navigate(
    input: &PlayerInput,
    state: &mut LimitMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> bool {
    let horizontal = input.was_pressed_or_repeated(InputButton::Left)
        || input.was_pressed_or_repeated(InputButton::Right);
    let up = input.was_pressed_or_repeated(InputButton::Up);
    let down = input.was_pressed_or_repeated(InputButton::Down);
    match &mut state.focus {
        LimitFocus::Root if horizontal => {
            state.command = match state.command {
                LimitCommand::Set => LimitCommand::Check,
                LimitCommand::Check => LimitCommand::Set,
            };
            true
        }
        LimitFocus::Root => {
            let direction = if input.was_pressed_or_repeated(InputButton::PagePrevious) {
                -1
            } else if input.was_pressed_or_repeated(InputButton::PageNext) {
                1
            } else {
                return false;
            };
            cycle_party_slot(&mut state.party_slot, memory, direction)
        }
        LimitFocus::Levels if horizontal || up || down => {
            let index = state.level.index() ^ if horizontal { 1 } else { 2 };
            if let Some(level) = LimitLevel::ALL.get(index) {
                state.level = *level;
            }
            true
        }
        LimitFocus::Attacks { selected } if up || down => {
            let count = CharacterState::party(memory, catalog, &state.party_slot)
                .map_or(0, |record| {
                    catalog.learned_limit_attacks(&record, &state.level).count()
                });
            if count <= 1 {
                return false;
            }
            *selected = (*selected + if up { count - 1 } else { 1 }) % count;
            true
        }
        LimitFocus::Confirmation { yes } if up || down => {
            *yes = !*yes;
            true
        }
        _ => false,
    }
}
