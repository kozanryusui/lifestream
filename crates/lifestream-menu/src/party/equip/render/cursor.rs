//! Equip cursor synchronization lives here.
//!
//! Category focus owns a steady category hand. Candidate focus blinks that
//! hand while showing a steady screen-local candidate hand above overlapping
//! window chrome.

use super::{
    super::{
        layout,
        state::{category_index, EquipMenuFocus, EquipMenuState},
    },
    EquipMenuUi,
};
use lifestream_ui::{animation::UiVisibilityAnimation, LifestreamUi};

use bevy::prelude::*;
use std::time::Duration;

/// Visible and hidden duration for the candidate-focus category cursor.
const CATEGORY_CURSOR_PHASE: Duration = Duration::from_nanos(33_333_333);

/// Synchronizes cursor positions, visibility, and candidate-focus blinking.
pub(super) fn update(
    commands: &mut Commands,
    ui: &LifestreamUi,
    mounted: &EquipMenuUi,
    state: &EquipMenuState,
) {
    let candidates = match &state.focus {
        EquipMenuFocus::Category => None,
        EquipMenuFocus::Candidates(candidates) => Some(candidates),
    };
    ui.set_cursor_position(
        commands,
        &mounted.header.surface,
        &mounted.category_cursor,
        layout::category_cursor(category_index(&state.category)),
        6.0,
    );
    let hand = mounted.category_cursor.hand;
    let should_blink = candidates.is_some();
    commands.queue(move |world: &mut World| {
        let Ok(mut entity) = world.get_entity_mut(hand) else {
            return;
        };
        entity.insert(Visibility::Inherited);
        if should_blink && !entity.contains::<UiVisibilityAnimation>() {
            entity.insert(UiVisibilityAnimation::blinking(CATEGORY_CURSOR_PHASE));
        } else if !should_blink {
            entity.remove::<UiVisibilityAnimation>();
        }
    });
    if let Some(candidates) = candidates {
        ui.set_cursor_position(
            commands,
            &mounted.candidate_cursor_canvas,
            &mounted.candidate_cursor,
            layout::candidate_cursor(candidates.selected, candidates.first_visible),
            mounted.candidate_cursor_z,
        );
        commands
            .entity(mounted.candidate_cursor.hand)
            .insert(Visibility::Inherited);
    } else {
        commands
            .entity(mounted.candidate_cursor.hand)
            .insert(Visibility::Hidden);
    }
}
