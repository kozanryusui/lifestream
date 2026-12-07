//! Party-menu cursor synchronization lives here.

use super::{
    command, layout,
    render::PartyMainUi,
    state::{PartyMainState, PartyMenuFocus},
};
use lifestream_ui::{animation::UiVisibilityAnimation, LifestreamUi};

use bevy::prelude::*;
use std::time::Duration;

/// Real duration of each visible or hidden selector blink phase.
const CURSOR_BLINK_PHASE: Duration = Duration::from_nanos(33_333_333);

/// Synchronizes cursor positions and focus visibility.
pub(super) fn update_cursors(
    commands: &mut Commands,
    ui: &LifestreamUi,
    state: &PartyMainState,
    mounted: &PartyMainUi,
) {
    if matches!(state.focus, PartyMenuFocus::Quit { .. }) {
        for cursor in [
            &mounted.command_cursor,
            &mounted.party_cursor,
            &mounted.order_source_cursor,
        ] {
            commands
                .entity(cursor.hand)
                .remove::<UiVisibilityAnimation>()
                .insert(Visibility::Hidden);
        }
        return;
    }
    ui.set_cursor_position(
        commands,
        &mounted.commands.surface,
        &mounted.command_cursor,
        layout::command_cursor_point(command::label_y(&state.selected_command)),
        5.0,
    );
    let mut entity = commands.entity(mounted.command_cursor.hand);
    if matches!(state.focus, PartyMenuFocus::Commands) {
        entity
            .remove::<UiVisibilityAnimation>()
            .insert(Visibility::Inherited);
    } else {
        entity.insert(UiVisibilityAnimation::blinking(CURSOR_BLINK_PHASE));
    }
    ui.set_cursor_position(
        commands,
        &mounted.party.surface,
        &mounted.party_cursor,
        layout::party_cursor_point(state.party_index),
        5.0,
    );
    let visibility = if matches!(state.focus, PartyMenuFocus::Commands) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    commands
        .entity(mounted.party_cursor.hand)
        .insert(visibility);
    if let PartyMenuFocus::Order {
        source: Some(source),
    } = &state.focus
    {
        let source_index = match source {
            lifestream_state::ActivePartySlot::First => 0,
            lifestream_state::ActivePartySlot::Second => 1,
            lifestream_state::ActivePartySlot::Third => 2,
        };
        ui.set_cursor_position(
            commands,
            &mounted.party.surface,
            &mounted.order_source_cursor,
            layout::order_source_cursor_point(source_index),
            5.1,
        );
        commands.entity(mounted.order_source_cursor.hand).insert((
            Visibility::Inherited,
            UiVisibilityAnimation::blinking(CURSOR_BLINK_PHASE),
        ));
    } else {
        commands
            .entity(mounted.order_source_cursor.hand)
            .remove::<UiVisibilityAnimation>()
            .insert(Visibility::Hidden);
    }
}
