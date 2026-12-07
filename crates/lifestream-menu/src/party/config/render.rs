//! Config windows and root options draw in native 640-by-480 menu coordinates.
//!
//! Content stays below the party transition overlay. Nested preview windows
//! explicitly retain their colors while ordinary windows follow memory.

use super::{
    selection::ConfigRow,
    state::{ConfigMenuState, Focus},
};
use crate::art::{MenuContext, MenuDraw, UiGrayBevelStyle};
use crate::party::config::layout;
use crate::party::region::Region;
use lifestream_app::preferences::Preferences;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_state::FF7Memory;

pub(super) use super::refresh::refresh;

/// Owns Config entities until the parent party transition removes them.
#[derive(Debug)]
pub(crate) struct ConfigMenuUi {
    /// Screen root owning all Config windows.
    pub(crate) screen: UiScreenHandle,
    /// Transition anchor above the Config content.
    pub(crate) command: UiWindowHandle,
    /// Root rows keyed by their selected value and speed.
    pub(super) rows: [Region<(usize, u8)>; 10],
    /// Help text and root cursor keyed by row and nested focus.
    pub(super) selection: Region<(ConfigRow, Focus)>,
    /// Editor content invalidated independently of root options.
    pub(super) editor: Region<EditorKey>,
    /// Screen canvas owning retained regions.
    pub(super) canvas: UiCanvas,
    /// Binding controls shown instead of root settings.
    pub(super) bindings: Option<Entity>,
}

/// Captures inputs controlling the nested editor's visible content.
#[derive(Debug, PartialEq)]
pub(super) struct EditorKey {
    /// Active editor owned by the Config interaction state.
    pub(super) focus: Focus,
    /// Selected preview corner in row-major order.
    pub(super) corner: usize,
    /// Selected RGB channel.
    pub(super) component: usize,
    /// Selected volume channel.
    pub(super) sound: usize,
    /// Preview channel values in the saved 0..255 range.
    pub(super) colors: [[u8; 3]; 4],
    /// Application music and effect volumes in percent.
    pub(super) volumes: [u8; 2],
}

/// Creates Config beneath the party transition overlay.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &ConfigMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    preferences: &Preferences,
) -> ConfigMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    for rect in [layout::HEADER_WINDOW, layout::SETTINGS_WINDOW] {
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
    let command = ctx.ui.spawn_screen_window(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 8 },
        layout::TITLE_WINDOW,
        WindowMode::Normal,
        (),
    );
    ctx.ui.label(
        ctx.commands,
        &command.surface,
        ctx.ui.text.game.menu.commands.config,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    let mut mounted = ConfigMenuUi {
        canvas: UiCanvas::new_child(command.surface.render_layers().clone(), 240.0, screen.root),
        rows: Default::default(),
        selection: Default::default(),
        editor: Default::default(),
        bindings: None,
        screen,
        command,
    };
    refresh(ctx, &mut mounted, state, memory, preferences, catalog);
    mounted
}

/// Draws a slider with a thirteen-native-pixel handle and caller-supplied travel.
pub(super) fn slider(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    x: i16,
    y: i16,
    width: u16,
    offset: i16,
    z: f32,
) {
    ui.gray_beveled_rect(
        commands,
        canvas,
        UiRectHighRes::new(x, y, width, 22),
        &UiGrayBevelStyle::ScrollbarTrack,
        z,
    );
    ui.gray_beveled_rect(
        commands,
        canvas,
        UiRectHighRes::new(x + offset, y, 13, 22),
        &UiGrayBevelStyle::ScrollbarThumb,
        z + 0.2,
    );
}

impl ConfigMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, _ui: &mut LifestreamUi) {
        commands.entity(self.screen.root).despawn();
    }
}
