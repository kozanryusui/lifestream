//! Equip candidate-focus input lives here.
//!
//! This module owns candidate navigation, confirmation, cancellation, sounds,
//! and the row-animation input gate. It reports focus and view changes to the
//! Equip dispatcher.

use super::{
    navigation,
    outcome::EquipInputOutcome,
    render::EquipViewChange,
    state::{EquipMenuFocus, EquipmentCandidateState},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::equipment;

use bevy::prelude::*;
use lifestream_state::ActivePartySlot;

/// Processes input while the candidate list owns focus.
pub(super) fn handle(
    input: &PlayerInput,
    party_slot: &ActivePartySlot,
    candidates: &mut EquipmentCandidateState,
    memory: &mut GameMemory,
    catalog: &ItemCatalog,
    sounds: &mut MessageWriter<PlaySound>,
    materia_handoff: &mut bool,
) -> EquipInputOutcome {
    if candidates.row_animation.is_some() {
        return EquipInputOutcome::Unchanged;
    }

    let navigation_outcome = navigation::handle_candidates(input, candidates, sounds);
    if candidates.row_animation.is_some() {
        return navigation_outcome;
    }

    if input.was_pressed_or_repeated(InputButton::Ok) {
        let Some(id) = candidates.entries.get(candidates.selected).cloned() else {
            return navigation_outcome;
        };
        if equipment::equip_candidate(&mut memory.memory, catalog, party_slot, &id) {
            if matches!(
                id,
                lifestream_state::EquipmentId::Weapon(_) | lifestream_state::EquipmentId::Armor(_)
            ) {
                *materia_handoff = true;
            }
            sounds.write(PlaySound::menu(SoundEffect::EquipmentChanged));
            return EquipInputOutcome::ChangeFocus {
                focus: EquipMenuFocus::Category,
                refresh: EquipViewChange::All,
            };
        }
        sounds.write(PlaySound::menu(SoundEffect::Error));
    } else if input.was_pressed_or_repeated(InputButton::Cancel) {
        return EquipInputOutcome::ChangeFocus {
            focus: EquipMenuFocus::Category,
            refresh: EquipViewChange::CandidateRows,
        };
    }

    navigation_outcome
}
