//! Equip candidate and party-slot navigation lives here.
//!
//! Candidate movement clamps to available entries, pages by eight rows, and
//! starts elapsed-time row motion at viewport boundaries. Party movement wraps
//! through occupied active slots without playing a sound.

use super::{
    outcome::EquipInputOutcome,
    render::EquipViewChange,
    state::{CandidateRowAnimation, EquipmentCandidateState},
};
use crate::party::helpers::cycle_party_slot;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;
use lifestream_state::ActivePartySlot;

/// Number of candidate rows advanced by page input.
const PAGE_ROWS: usize = 8;

/// Processes candidate selector movement and paging.
pub(super) fn handle_candidates(
    input: &PlayerInput,
    candidates: &mut EquipmentCandidateState,
    sounds: &mut MessageWriter<PlaySound>,
) -> EquipInputOutcome {
    if input.was_pressed_or_repeated(InputButton::Up) && candidates.selected > 0 {
        candidates.selected -= 1;
        if candidates.selected < candidates.first_visible {
            candidates.first_visible = candidates.selected;
            candidates.row_animation = Some(CandidateRowAnimation::Backward);
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(selection_change(candidates));
    }
    if input.was_pressed_or_repeated(InputButton::Down)
        && candidates.selected + 1 < candidates.entries.len()
    {
        candidates.selected += 1;
        if candidates.selected >= candidates.first_visible + PAGE_ROWS {
            candidates.row_animation = Some(CandidateRowAnimation::Forward);
        }
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(selection_change(candidates));
    }
    if input.was_pressed_or_repeated(InputButton::PagePrevious) && candidates.selected >= PAGE_ROWS
    {
        candidates.selected -= PAGE_ROWS;
        candidates.first_visible = candidates.first_visible.saturating_sub(PAGE_ROWS);
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(EquipViewChange::CandidateRows);
    }
    if input.was_pressed_or_repeated(InputButton::PageNext)
        && candidates.selected + PAGE_ROWS < candidates.entries.len()
    {
        candidates.selected += PAGE_ROWS;
        candidates.first_visible = (candidates.first_visible + PAGE_ROWS)
            .min(candidates.entries.len().saturating_sub(PAGE_ROWS));
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return EquipInputOutcome::Refresh(EquipViewChange::CandidateRows);
    }
    EquipInputOutcome::Unchanged
}

/// Switches to the next occupied party slot in `direction`.
pub(super) fn switch_party_member(
    party_slot: &mut ActivePartySlot,
    memory: &lifestream_state::FF7Memory,
    direction: isize,
) -> EquipInputOutcome {
    if cycle_party_slot(party_slot, memory, direction) {
        EquipInputOutcome::Refresh(EquipViewChange::All)
    } else {
        EquipInputOutcome::Unchanged
    }
}

/// Maps a selector move to detail-only or row-root invalidation.
fn selection_change(candidates: &EquipmentCandidateState) -> EquipViewChange {
    if candidates.row_animation.is_some() {
        EquipViewChange::CandidateRows
    } else {
        EquipViewChange::Details
    }
}
