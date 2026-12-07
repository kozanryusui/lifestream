//! Limit confirmation and cancellation decisions live here.
//!
//! These actions change focus or commit a checked memory transaction. The
//! input system owns navigation, rendering, and transitions back to Main.

use super::state::{LimitCommand, LimitFocus, LimitMenuState};
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::LimitLevel;
use lifestream_media::audio::SoundEffect;
use lifestream_state::character_state::CharacterState;
use lifestream_state::{FF7Memory, LimitSelectionResult};

/// Confirms the active selector and returns its optional sound.
pub(super) fn confirm(
    state: &mut LimitMenuState,
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
) -> Option<SoundEffect> {
    match state.focus {
        LimitFocus::Root => {
            state.level = LimitLevel::First;
            state.focus = LimitFocus::Levels;
            None
        }
        LimitFocus::Levels => {
            let learned = CharacterState::party(memory, catalog, &state.party_slot)
                .is_ok_and(|record| record.has_learned_limit_level(&state.level));
            if !learned {
                return Some(SoundEffect::Error);
            }
            state.focus = match state.command {
                LimitCommand::Set => LimitFocus::Confirmation { yes: false },
                LimitCommand::Check => {
                    let has_attack = CharacterState::party(memory, catalog, &state.party_slot)
                        .is_ok_and(|record| {
                            catalog
                                .learned_limit_attacks(&record, &state.level)
                                .next()
                                .is_some()
                        });
                    if !has_attack {
                        return Some(SoundEffect::Error);
                    }
                    LimitFocus::Attacks { selected: 0 }
                }
            };
            None
        }
        LimitFocus::Attacks { .. } => None,
        LimitFocus::Confirmation { yes: false } => {
            state.focus = LimitFocus::Levels;
            Some(SoundEffect::Cursor)
        }
        LimitFocus::Confirmation { yes: true } => {
            if memory.select_limit_level(&state.party_slot, &state.level)
                != LimitSelectionResult::Applied
            {
                return Some(SoundEffect::Error);
            }
            state.focus = LimitFocus::Root;
            state.message_seconds = Some(0.0);
            Some(SoundEffect::Cursor)
        }
    }
}

/// Cancels a nested selector while retaining its root command and level.
pub(super) fn cancel(state: &mut LimitMenuState) -> Option<SoundEffect> {
    match state.focus {
        LimitFocus::Levels => {
            state.focus = LimitFocus::Root;
            (state.command == LimitCommand::Check).then_some(SoundEffect::Back)
        }
        LimitFocus::Attacks { .. } | LimitFocus::Confirmation { .. } => {
            state.focus = LimitFocus::Levels;
            Some(SoundEffect::Back)
        }
        LimitFocus::Root => None,
    }
}
