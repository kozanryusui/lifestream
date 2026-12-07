//! Magic actions update selection and report transaction outcomes to the host.
//!
//! Display snapshots supply ability selection. Execution revalidates current
//! memory before charging MP; rejected actions preserve presentation snapshots.

use super::{
    list,
    state::{MagicFocus, MagicMenuState},
};
use crate::party::{
    helpers::cycle_party_slot,
    outcome::{ActionOutcome, MenuChange},
};
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::CharacterId;
use lifestream_media::audio::SoundEffect;
use lifestream_state::rules::menu_use::{
    self, MenuUseFailure, MenuUseSource, MenuUseTarget, MenuUseTargets,
};
use lifestream_state::FF7Memory;

/// Processes settled input without manipulating entity handles or host transitions.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut MagicMenuState,
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
) -> ActionOutcome {
    let mut change = MenuChange::Presentation;
    let mut sound = SoundEffect::Cursor;
    if input.was_pressed(InputButton::Cancel) {
        sound = SoundEffect::Back;
        match state.focus {
            MagicFocus::Categories => return ActionOutcome::ReturnToMain,
            MagicFocus::List => state.focus = MagicFocus::Categories,
            MagicFocus::Targets => state.focus = MagicFocus::List,
        }
    } else if state.focus == MagicFocus::Categories {
        if input.was_pressed(InputButton::Ok) {
            let (summon, skill) = memory.magic_category_unlocks();
            if state.category == 1 && !summon || state.category == 2 && !skill {
                sound = SoundEffect::Error;
            } else {
                state.focus = MagicFocus::List;
            }
        } else if input.was_pressed_or_repeated(InputButton::Up) {
            state.category = (state.category + 2) % 3;
        } else if input.was_pressed_or_repeated(InputButton::Down) {
            state.category = (state.category + 1) % 3;
        } else {
            let direction = if input.was_pressed_or_repeated(InputButton::PagePrevious) {
                -1
            } else if input.was_pressed_or_repeated(InputButton::PageNext) {
                1
            } else {
                return ActionOutcome::Unchanged;
            };
            cycle_party_slot(&mut state.party_slot, memory, direction);
        }
    } else {
        let Some(character) = state
            .characters
            .get(state.party_slot.index())
            .and_then(Option::as_ref)
        else {
            return ActionOutcome::Unchanged;
        };
        let cells = list::cells(character, catalog, memory, state.category);
        let Some(list) = state.lists.get(state.category) else {
            return ActionOutcome::Unchanged;
        };
        let source = cells
            .get(list.selected)
            .and_then(|cell| *cell)
            .map(|ability| MenuUseSource::Spell {
                caster: character.identity,
                ability: ability.id.clone(),
            });
        if input.was_pressed(InputButton::Ok) {
            if state.category != 0 {
                return ActionOutcome::Unchanged;
            }
            let result = if let Some(source) = source {
                if state.focus == MagicFocus::List {
                    menu_use::availability(memory, catalog, &source).map(|_| {
                        state.focus = MagicFocus::Targets;
                        state.all = false;
                    })
                } else {
                    let target = if state.all {
                        MenuUseTarget::ActiveParty
                    } else {
                        MenuUseTarget::Character(
                            memory
                                .party_members()
                                .get(state.target)
                                .cloned()
                                .unwrap_or(CharacterId::None),
                        )
                    };
                    let result = menu_use::execute(memory, catalog, &source, &target);
                    if result.is_ok() {
                        change = MenuChange::Characters;
                        sound = SoundEffect::Id(0x107);
                    }
                    result.map(|_| ())
                }
            } else {
                Err(MenuUseFailure::Unavailable)
            };
            if let Err(failure) = result {
                sound = SoundEffect::Error;
                if failure == MenuUseFailure::InsufficientMp {
                    state.message_seconds = Some(0.0);
                }
            }
        } else if state.focus == MagicFocus::Targets {
            if input.was_pressed_or_repeated(InputButton::Up) {
                state.target = (state.target + 2) % 3;
            } else if input.was_pressed_or_repeated(InputButton::Down) {
                state.target = (state.target + 1) % 3;
            } else if [
                InputButton::Left,
                InputButton::Right,
                InputButton::PagePrevious,
                InputButton::PageNext,
            ]
            .into_iter()
            .any(|button| input.was_pressed(button))
            {
                if source
                    .as_ref()
                    .and_then(|source| menu_use::availability(memory, catalog, source).ok())
                    .is_some_and(|policy| policy == MenuUseTargets::CharacterOrParty)
                {
                    state.all = !state.all;
                } else {
                    return ActionOutcome::Unchanged;
                }
            } else {
                return ActionOutcome::Unchanged;
            }
        } else {
            if !super::navigation::grid(input, state, cells.len()) {
                return ActionOutcome::Unchanged;
            }
        }
    }

    ActionOutcome::Refresh { change, sound }
}
