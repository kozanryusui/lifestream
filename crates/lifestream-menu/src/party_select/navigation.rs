//! Party and reserve selector movement lives here.
//!
//! Party rows wrap, reserve cells clamp, and crossing the left grid edge returns
//! to the party. Inspection retains both selectors without accepting movement.

use super::state::{PartySelectState, SelectionRegion};
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;

/// Moves the active selector and emits sounds only for movement within a region.
pub(super) fn navigate(
    input: &PlayerInput,
    state: &mut PartySelectState,
    sounds: &mut MessageWriter<PlaySound>,
) -> bool {
    if state.inspection.is_some() {
        return false;
    }
    let old_region = state.region;
    let old_party = state.party_index;
    let old_reserve = state.reserve_index;
    if input.was_pressed_or_repeated(InputButton::Up) {
        match state.region {
            SelectionRegion::Party => state.party_index = (state.party_index + 2) % 3,
            SelectionRegion::Reserve if state.reserve_index >= 3 => state.reserve_index -= 3,
            _ => {}
        }
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        match state.region {
            SelectionRegion::Party => state.party_index = (state.party_index + 1) % 3,
            SelectionRegion::Reserve if state.reserve_index < 6 => state.reserve_index += 3,
            _ => {}
        }
    } else if input.was_pressed_or_repeated(InputButton::Left)
        && state.region == SelectionRegion::Reserve
    {
        if state.reserve_index.is_multiple_of(3) {
            state.region = SelectionRegion::Party;
        } else {
            state.reserve_index -= 1;
        }
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        match state.region {
            SelectionRegion::Party => state.region = SelectionRegion::Reserve,
            SelectionRegion::Reserve if state.reserve_index % 3 < 2 => state.reserve_index += 1,
            _ => {}
        }
    }
    let moved = old_party != state.party_index || old_reserve != state.reserve_index;
    if moved {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }
    moved || old_region != state.region
}
