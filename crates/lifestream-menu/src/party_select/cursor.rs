//! Party-selection active and latched-source hands live here.
//!
//! Content roots own the hands. UI visibility animation drives inspection and
//! retained-source blinking until the selection host replaces that content.

use super::state::{PartySelectState, SelectionRegion};
use lifestream_ui::{
    animation::UiVisibilityAnimation, canvas::UiCanvas, LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_state::{ActivePartySlot, PartySelectionPosition};
use std::time::Duration;

/// Visible and hidden duration for a hand using two native 60 Hz menu frames.
const BLINK_PHASE: Duration = Duration::from_nanos(33_333_333);

/// Draws selector hands in screen-local native menu pixels.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    state: &PartySelectState,
    z: f32,
) {
    if state.inspection.is_none() || state.region == SelectionRegion::Party {
        let point = match state.region {
            SelectionRegion::Party => {
                UiPointHighRes::new(0, 120.0 + 137.0 * state.party_index as f32)
            }
            SelectionRegion::Reserve => UiPointHighRes::new(
                326.0 + 77.0 * (state.reserve_index % 3) as f32,
                223.0 + 99.0 * (state.reserve_index / 3) as f32,
            ),
        };
        let cursor = ui.hand_cursor(commands, canvas, (), point, z);
        if state.inspection.is_some() {
            commands
                .entity(cursor.hand)
                .insert(UiVisibilityAnimation::blinking(BLINK_PHASE));
        }
    }
    let Some(source) = &state.source else {
        return;
    };
    let point = match source {
        PartySelectionPosition::Party(slot) => {
            let row = match slot {
                ActivePartySlot::First => 0,
                ActivePartySlot::Second => 1,
                ActivePartySlot::Third => 2,
            };
            UiPointHighRes::new(-5, 113.0 + 137.0 * row as f32)
        }
        PartySelectionPosition::Reserve(slot) => UiPointHighRes::new(
            321.0 + 77.0 * (slot.index() % 3) as f32,
            217.0 + 99.0 * (slot.index() / 3) as f32,
        ),
    };
    let cursor = ui.hand_cursor(commands, canvas, (), point, z - 0.1);
    commands
        .entity(cursor.hand)
        .insert(UiVisibilityAnimation::blinking(BLINK_PHASE));
}
