//! Party panel slide attachment lives here.

use super::{layout, render::PartyMainUi};
use lifestream_ui::{animation::UiAnimationToken, LifestreamUi};

use bevy::prelude::*;

/// Starts the opening or closing four-window slide.
pub(super) fn start(
    commands: &mut Commands,
    ui: &LifestreamUi,
    mounted: &PartyMainUi,
    closing: bool,
) {
    let pairs = [
        (
            &mounted.party,
            layout::party_start_rect(),
            layout::party_rect(),
        ),
        (
            &mounted.commands,
            layout::command_start_rect(),
            layout::command_rect(),
        ),
        (
            &mounted.time,
            layout::time_start_rect(),
            layout::time_rect(),
        ),
        (
            &mounted.location,
            layout::location_start_rect(),
            layout::location_rect(),
        ),
    ];
    for (index, (window, start, end)) in pairs.into_iter().enumerate() {
        let token = UiAnimationToken(0x500 + index as u32);
        if closing {
            ui.animate_window_position(
                commands,
                window,
                end,
                start,
                layout::WINDOW_SLIDE_DURATION,
                token,
            );
        } else {
            ui.animate_window_position(
                commands,
                window,
                start,
                end,
                layout::WINDOW_SLIDE_DURATION,
                token,
            );
        }
    }
}
