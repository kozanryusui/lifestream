//! Materia Check category and learned-ability input lives here.

use super::outcome::MateriaInputOutcome;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;
use lifestream_state::{ActivePartySlot, FF7Memory};

use super::super::state::{
    MateriaAbilityFamily, MateriaHeaderCommand, MateriaMenuFocus, MateriaMenuState,
};

/// Processes Check category and nested ability-list input.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    match &mut state.focus {
        MateriaMenuFocus::Check { selected } => {
            let families = super::super::abilities::families(memory, catalog, &state.party_slot);
            if input.was_pressed_or_repeated(InputButton::Up) && *selected > 0 {
                *selected -= 1;
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Down)
                && *selected + 1 < families.len()
            {
                *selected += 1;
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                MateriaInputOutcome::Refresh
            } else if input.was_pressed_or_repeated(InputButton::Ok) {
                let Some(family) = families.get(*selected).cloned() else {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    return MateriaInputOutcome::Unchanged;
                };
                let entries =
                    super::super::abilities::entries(memory, catalog, &state.party_slot, &family);
                if entries.is_empty() {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    MateriaInputOutcome::Unchanged
                } else {
                    state.focus = MateriaMenuFocus::Abilities {
                        family,
                        selected: 0,
                        first_visible: 0,
                    };
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                    MateriaInputOutcome::Refresh
                }
            } else if input.was_pressed_or_repeated(InputButton::Cancel) {
                state.focus = MateriaMenuFocus::Header(MateriaHeaderCommand::Check);
                sounds.write(PlaySound::menu(SoundEffect::Back));
                MateriaInputOutcome::Refresh
            } else {
                MateriaInputOutcome::Unchanged
            }
        }
        MateriaMenuFocus::Abilities {
            family,
            selected,
            first_visible,
        } => {
            if input.was_pressed_or_repeated(InputButton::Cancel) {
                let family_index =
                    super::super::abilities::families(memory, catalog, &state.party_slot)
                        .iter()
                        .position(|candidate| candidate == family)
                        .unwrap_or(0);
                state.focus = MateriaMenuFocus::Check {
                    selected: family_index,
                };
                sounds.write(PlaySound::menu(SoundEffect::Back));
                return MateriaInputOutcome::Refresh;
            }
            ability_input(
                input,
                family,
                selected,
                first_visible,
                memory,
                catalog,
                &state.party_slot,
                sounds,
            )
        }
        _ => MateriaInputOutcome::Unchanged,
    }
}

/// Processes movement and cancellation in a nested ability list.
fn ability_input(
    input: &PlayerInput,
    family: &mut MateriaAbilityFamily,
    selected: &mut usize,
    first_visible: &mut usize,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    sounds: &mut MessageWriter<PlaySound>,
) -> MateriaInputOutcome {
    let entries = super::super::abilities::entries(memory, catalog, party_slot, family);
    let columns = family.columns();
    let previous = *selected;
    if input.was_pressed_or_repeated(InputButton::Left) {
        *selected = selected.saturating_sub(1);
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        *selected = (*selected + 1).min(entries.len().saturating_sub(1));
    } else if input.was_pressed_or_repeated(InputButton::Up) {
        *selected = selected.saturating_sub(columns);
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        *selected = (*selected + columns).min(entries.len().saturating_sub(1));
    }
    if *selected == previous {
        return MateriaInputOutcome::Unchanged;
    }
    let visible_entries = columns * 3;
    if *selected < *first_visible {
        *first_visible = (*selected / columns) * columns;
    } else if *selected >= *first_visible + visible_entries {
        *first_visible = ((*selected / columns).saturating_sub(2)) * columns;
    }
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    MateriaInputOutcome::Refresh
}
