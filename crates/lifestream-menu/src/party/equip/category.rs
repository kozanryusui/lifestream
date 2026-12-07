//! Equip category-focus actions live here.
//!
//! This module preserves navigation and action precedence. It mutates selector
//! state or authoritative memory and reports the affected view group to the
//! input dispatcher.

use super::{
    candidates, navigation,
    outcome::EquipInputOutcome,
    render::EquipViewChange,
    state::{category_at, category_index, EquipMenuFocus, EquipmentCandidateState},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::equipment;

use bevy::prelude::*;
use lifestream_state::{ActivePartySlot, EquipmentCategory};

/// Processes category navigation and actions in precedence order.
pub(super) fn handle(
    input: &PlayerInput,
    party_slot: &mut ActivePartySlot,
    category: &mut EquipmentCategory,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
    materia_handoff: bool,
    materia_available: bool,
) -> EquipInputOutcome {
    if input.was_pressed_or_repeated(InputButton::Up) {
        *category = category_at(category_index(category) + 2);
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(EquipViewChange::Details);
    }
    if input.was_pressed_or_repeated(InputButton::Down) {
        *category = category_at(category_index(category) + 1);
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(EquipViewChange::Details);
    }
    if input.was_pressed_or_repeated(InputButton::PagePrevious) {
        return navigation::switch_party_member(party_slot, &memory.memory, -1);
    }
    if input.was_pressed_or_repeated(InputButton::PageNext) {
        return navigation::switch_party_member(party_slot, &memory.memory, 1);
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        if materia_handoff && materia_available {
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
            return EquipInputOutcome::TransitionToMateria;
        }
        sounds.write(PlaySound::menu(SoundEffect::Back));
        return EquipInputOutcome::TransitionToMain;
    }
    if input.was_pressed_or_repeated(InputButton::Ok) {
        return open_candidates(party_slot, category, memory, catalog, sounds);
    }
    if input.was_pressed_or_repeated(InputButton::Switch) && materia_available {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::TransitionToMateria;
    }
    if input.was_pressed_or_repeated(InputButton::Menu)
        && *category == EquipmentCategory::Accessory
        && !memory.memory.is_equipment_locked()
        && equipment::remove_accessory(&mut memory.memory, catalog, party_slot)
    {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        return EquipInputOutcome::Refresh(EquipViewChange::All);
    }
    EquipInputOutcome::Unchanged
}

/// Builds and enters the selected category's candidate list.
fn open_candidates(
    party_slot: &ActivePartySlot,
    category: &EquipmentCategory,
    memory: &GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
) -> EquipInputOutcome {
    let entries = candidates::build(&memory.memory, catalog, category, party_slot);
    if entries.is_empty() || memory.memory.is_equipment_locked() {
        sounds.write(PlaySound::menu(SoundEffect::Error));
        return EquipInputOutcome::Unchanged;
    }
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    EquipInputOutcome::ChangeFocus {
        focus: EquipMenuFocus::Candidates(EquipmentCandidateState {
            entries,
            selected: 0,
            first_visible: 0,
            row_animation: None,
        }),
        refresh: EquipViewChange::CandidateRows,
    }
}
