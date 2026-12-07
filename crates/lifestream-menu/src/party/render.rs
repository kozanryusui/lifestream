//! Party top-menu screen construction lives here.
//!
//! The renderer constructs windows and content. [`PartyMainUi`] retains handles
//! required by animation, cursor movement, and refreshes.

/// Exposes Main-screen ownership to the parent menu module.
pub(crate) use super::mounted::PartyMainUi;
use super::{
    layout, overview, panel_animation, rows,
    state::{PartyMainState, PartyMenuSession},
};
use crate::art::MenuContext;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::window::UiWindowId;

use bevy::prelude::*;
use lifestream_state::FF7Memory;
use lifestream_types::WindowMode;

/// Cursor depth within a party-menu window.
const CURSOR_Z: f32 = 5.0;

/// Spawns the party top menu at its four off-screen animation endpoints.
pub(crate) fn spawn_party_menu(
    ctx: &mut MenuContext,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    session: &PartyMenuSession,
) -> PartyMainUi {
    spawn(ctx, memory, catalog, &session.main, true, false)
}

/// Spawns Main with collapsed command chrome for a submenu return.
pub(super) fn spawn_party_menu_returning(
    ctx: &mut MenuContext,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    state: &PartyMainState,
) -> PartyMainUi {
    spawn(ctx, memory, catalog, state, false, true)
}

/// Spawns party-menu chrome and content for opening or submenu return.
fn spawn(
    ctx: &mut MenuContext,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    state: &PartyMainState,
    opening: bool,
    returning: bool,
) -> PartyMainUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let colors = memory.window_corner_colors();
    let party_rect = if opening {
        layout::party_start_rect()
    } else {
        layout::party_rect()
    };
    let command_rect = if opening {
        layout::command_start_rect()
    } else if returning {
        super::equip::layout::command_rect()
    } else {
        layout::command_rect()
    };
    let time_rect = if opening {
        layout::time_start_rect()
    } else {
        layout::time_rect()
    };
    let location_rect = if opening {
        layout::location_start_rect()
    } else {
        layout::location_rect()
    };
    let party = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 0 },
        party_rect,
        WindowMode::Normal,
        colors,
        (),
    );
    let mut command_window = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 3 },
        command_rect,
        WindowMode::Normal,
        colors,
        (),
    );
    if returning {
        command_window.surface = command_window
            .surface
            .with_dimensions(&layout::command_rect());
    }
    let time = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 1 },
        time_rect,
        WindowMode::Normal,
        colors,
        (),
    );
    let location = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 2 },
        location_rect,
        WindowMode::Normal,
        colors,
        (),
    );

    let party_content = ctx.ui.spawn_content(ctx.commands, &party.surface);
    let command_content = ctx.ui.spawn_content(ctx.commands, &command_window.surface);
    rows::draw(ctx, &party_content, memory, catalog);
    if !returning {
        overview::draw_commands(ctx.commands, ctx.ui, &command_content, memory);
    }
    let time_content = ctx.ui.spawn_content(ctx.commands, &time.surface);
    overview::draw_time_and_gil(ctx.commands, ctx.ui, &time_content, memory);
    overview::draw_location(ctx.commands, ctx.ui, &location.surface, memory);

    let command_cursor = ctx.ui.hand_cursor(
        ctx.commands,
        &command_window.surface,
        if returning {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
        layout::command_cursor_point(super::command::label_y(&state.selected_command)),
        CURSOR_Z,
    );
    let party_cursor = ctx.ui.hand_cursor(
        ctx.commands,
        &party.surface,
        Visibility::Hidden,
        layout::party_cursor_point(state.party_index),
        CURSOR_Z,
    );
    let order_source_cursor = ctx.ui.hand_cursor(
        ctx.commands,
        &party.surface,
        Visibility::Hidden,
        layout::order_source_cursor_point(state.party_index),
        CURSOR_Z + 0.1,
    );

    let mounted = PartyMainUi {
        quit: None,
        screen,
        party,
        commands: command_window,
        time,
        location,
        party_content,
        time_content,
        time_shown: overview::time_display(memory),
        command_content,
        transition_command: None,
        command_cursor,
        party_cursor,
        order_source_cursor,
    };
    if opening {
        panel_animation::start(ctx.commands, ctx.ui, &mounted, false);
    }
    mounted
}

/// Rebuilds party-row content after an authoritative Order mutation.
pub(super) fn refresh_party_rows(
    ctx: &mut MenuContext,
    mounted: &mut PartyMainUi,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    ctx.commands
        .entity(mounted.party_content.content_root)
        .despawn();
    mounted.party_content = ctx.ui.spawn_content(ctx.commands, &mounted.party.surface);
    rows::draw(ctx, &mounted.party_content, memory, catalog);
}
