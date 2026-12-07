//! Magic windows, clipped lists, and replaceable content live here.

use super::handles::MagicMenuUi;
use super::state::MagicMenuState;
use crate::art::MenuContext;
use crate::party::magic::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    canvas::UiCanvas, draw::UiDrawTarget, resources::FontColor, window::UiWindowId, WindowMode,
};

use lifestream_state::FF7Memory;

pub(super) use super::refresh::refresh;

/// Opens Magic beneath the party transition overlay.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &MagicMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> MagicMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    for rect in [
        layout::HEADER_WINDOW,
        layout::DESCRIPTION_WINDOW,
        layout::LIST_WINDOW,
    ] {
        ctx.ui.spawn_screen_window_with_colors(
            ctx.commands,
            &screen,
            UiWindowId::Party { depth: 4 },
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
    let mut mounted = MagicMenuUi {
        screen,
        command,
        canvas,
        revision: 0,
        header: Default::default(),
        title: None,
        categories: Default::default(),
        rows: Default::default(),
        details: Default::default(),
        targets: Default::default(),
        message: Default::default(),
        category_cursor: None,
        list_cursor: None,
        target_cursor: None,
        available_text: ctx
            .ui
            .clipped_text_style(FontColor::White, layout::LIST_CLIP_RECT),
        disabled_text: ctx
            .ui
            .clipped_text_style(FontColor::Normal, layout::LIST_CLIP_RECT),
    };
    refresh(ctx, &mut mounted, state, memory, catalog);
    mounted
}
