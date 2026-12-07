//! Party-selection window geometry and entity ownership live here.
//!
//! Hosts retain these handles until their transition replaces the screen.

use super::{render::refresh, state::PartySelectState};
use crate::art::MenuContext;
use crate::party_select::layout;
use bevy::prelude::*;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::{
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    UiPointHighRes, WindowMode,
};

/// Owns party-selection entities until the host replaces or closes the screen.
#[derive(Resource, Debug)]
pub(crate) struct PartySelectUi {
    /// Root of all windows and content for this screen.
    pub(crate) screen: UiScreenHandle,
    /// Collapsed PHS or Reform title used by the transition host.
    pub(crate) command: UiWindowHandle,
    /// Replaceable text and cursor group.
    pub(super) content: Option<Entity>,
    /// Replaceable portrait group, hidden during ordinary PHS closing.
    pub(crate) portraits: Option<Entity>,
}

/// Constructs the four selection windows and title at settled native geometry.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &PartySelectState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> PartySelectUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    for (depth, rect) in [
        (5, layout::HELP_WINDOW),
        (4, layout::PARTY_WINDOW),
        (4, layout::INSPECTION_WINDOW),
        (3, layout::RESERVE_WINDOW),
    ] {
        ctx.ui.spawn_screen_window_with_colors(
            ctx.commands,
            &screen,
            UiWindowId::Party { depth },
            rect,
            WindowMode::Normal,
            memory.window_corner_colors(),
            (),
        );
    }
    let command = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 6 },
        layout::TITLE_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    ctx.ui.fitted_label(
        ctx.commands,
        &command.surface,
        if state.mode.is_some() {
            ctx.ui.text.game.party_select.reform
        } else {
            ctx.ui.text.game.menu.commands.phs
        },
        FontColor::White,
        UiPointHighRes::new(32, if state.mode.is_some() { 14 } else { 13 }),
        // The title window is 164 pixels wide.
        122.0,
        5.0,
    );
    let mut mounted = PartySelectUi {
        screen,
        command,
        content: None,
        portraits: None,
    };
    refresh(ctx, &mut mounted, state, memory, catalog);
    mounted
}
