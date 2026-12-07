//! Limit active and retained-command cursors live here.

use super::{
    layout,
    state::{LimitCommand, LimitFocus, LimitMenuState},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    animation::UiVisibilityAnimation, canvas::UiCanvas, LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_state::FF7Memory;
use std::time::Duration;

/// Draws the active selector and the nested focus's blinking root selector.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    state: &LimitMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    z: f32,
) {
    if matches!(state.focus, LimitFocus::Confirmation { .. }) {
        return;
    }
    let check = state.command == LimitCommand::Check;
    let root = ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(
            if check {
                layout::check_command_x(ui, canvas) - 44.0
            } else {
                293.0
            },
            84.0,
        ),
        z,
    );
    if state.focus != LimitFocus::Root {
        // Each phase lasts two native 60 Hz menu frames.
        commands
            .entity(root.hand)
            .insert(UiVisibilityAnimation::blinking(Duration::from_secs_f32(
                2.0 / 60.0,
            )));
    }
    let point = match state.focus {
        LimitFocus::Levels => layout::level_cursor(&state.level, check),
        LimitFocus::Attacks { selected } => {
            let slot =
                CharacterState::party(memory, catalog, &state.party_slot).map_or(0, |record| {
                    catalog
                        .learned_limit_attacks(&record, &state.level)
                        .nth(selected)
                        .map_or(0, |(slot, _)| slot.index())
                });
            UiPointHighRes::new(
                28.0 + 292.0 * (state.level.index() % 2) as f32,
                225.0 + 137.0 * (state.level.index() / 2) as f32 + 34.0 * slot as f32,
            )
        }
        _ => return,
    };
    ui.hand_cursor(commands, canvas, (), point, z);
}
