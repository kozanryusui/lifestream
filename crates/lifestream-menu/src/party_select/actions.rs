//! Party-selection input commits and local cancellation live here.
//!
//! The host consumes close outcomes. Accepted swaps commit immediately through
//! the game domain; local Cancel never also closes the screen.

use super::{
    navigation,
    state::{PartySelectState, SelectionRegion},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::party_selection;

use bevy::prelude::*;
use lifestream_state::PartySelectionResult;

/// Reports which host action follows input processing.
#[derive(PartialEq, Eq)]
pub(crate) enum SelectionOutcome {
    /// No visible state changed.
    Unchanged,
    /// Content or cursor state needs refreshing.
    Changed,
    /// The party size closes the screen and the host must start closing.
    Close,
}

/// Advances navigation, source selection, inspection, and completion requests.
pub(crate) fn handle(
    input: &PlayerInput,
    state: &mut PartySelectState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
    delta_seconds: f32,
) -> SelectionOutcome {
    state.elapsed += delta_seconds;
    let help_phase = !((state.elapsed * 60.0 / 128.0) as u64).is_multiple_of(2);
    let mut changed = state.mode.is_some() && help_phase != state.help_phase;
    state.help_phase = help_phase;
    changed |= navigation::navigate(input, state, sounds);
    let confirm = input.was_pressed_or_repeated(InputButton::Ok);
    let cancel = input.was_pressed_or_repeated(InputButton::Cancel);
    if confirm || cancel {
        if state.inspection.take().is_some() {
            sounds.write(PlaySound::menu(SoundEffect::Back));
            return SelectionOutcome::Changed;
        }
        if confirm {
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
            let Some(position) = state.position() else {
                return SelectionOutcome::Unchanged;
            };
            if state
                .roster
                .character(&memory.memory, &position)
                .is_some_and(|id| memory.memory.is_character_locked(&id))
            {
                sounds.write(PlaySound::menu(SoundEffect::Error));
            } else if let Some(source) = &state.source {
                match party_selection::exchange(
                    &mut memory.memory,
                    catalog,
                    &mut state.roster,
                    source,
                    &position,
                ) {
                    PartySelectionResult::Exchanged => state.source = None,
                    PartySelectionResult::Inspect(character) => {
                        state.source = None;
                        state.inspection = Some(character);
                    }
                    PartySelectionResult::Locked | PartySelectionResult::InvalidRoster => {
                        sounds.write(PlaySound::menu(SoundEffect::Error));
                    }
                }
            } else {
                state.source = Some(position);
            }
            changed = true;
        } else if state.source.take().is_some() {
            if state.region == SelectionRegion::Party {
                sounds.write(PlaySound::menu(SoundEffect::Back));
            }
            return SelectionOutcome::Changed;
        }
    }
    let start = state.mode.is_some() && input.was_pressed_or_repeated(InputButton::Start);
    if start || (cancel && !confirm) {
        let occupied = memory
            .memory
            .party_members()
            .iter()
            .filter(|id| memory.memory.character_record(id).is_some())
            .count();
        if state.closes_with(occupied) {
            sounds.write(PlaySound::menu(if state.mode.is_some() {
                SoundEffect::Cursor
            } else {
                SoundEffect::Back
            }));
            return SelectionOutcome::Close;
        }
        sounds.write(PlaySound::menu(SoundEffect::Error));
    }
    if changed {
        SelectionOutcome::Changed
    } else {
        SelectionOutcome::Unchanged
    }
}
