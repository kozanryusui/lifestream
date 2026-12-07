//! Item windows and party summaries use native 640 by 480 menu coordinates.

use super::{handles::ItemMenuUi, state::ItemMenuState};
use crate::art::MenuContext;
use crate::party::item::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::{
    canvas::UiCanvas, draw::UiDrawTarget, resources::FontColor, window::UiWindowId, UiPointHighRes,
    WindowMode,
};

pub(super) use super::refresh::refresh;

/// Opens Item beneath the party transition overlay.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &ItemMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> ItemMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    for (depth, rect) in [
        (3, layout::LIST_WINDOW),
        (4, layout::TABS_WINDOW),
        (4, layout::DESCRIPTION_WINDOW),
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
        UiWindowId::Party { depth: 8 },
        layout::TITLE_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    let canvas = UiCanvas::new_child(command.surface.render_layers().clone(), 240.0, screen.root);
    let mut mounted = ItemMenuUi {
        screen,
        command,
        canvas,
        revision: 0,
        party_revision: 0,
        party: Default::default(),
        tabs: Default::default(),
        rows: Default::default(),
        selection: Default::default(),
        message: Default::default(),
        tab_cursor: None,
        list_cursor: None,
        target_cursor: None,
        swap_cursor: None,
        available_text: ctx
            .ui
            .clipped_text_style(FontColor::White, layout::LIST_CLIP_RECT),
        disabled_text: ctx
            .ui
            .clipped_text_style(FontColor::Normal, layout::LIST_CLIP_RECT),
    };
    ctx.ui.label(
        ctx.commands,
        &mounted.command.surface,
        ctx.ui.text.game.menu.commands.item,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    refresh(ctx, &mut mounted, state, memory, catalog);
    mounted
}
