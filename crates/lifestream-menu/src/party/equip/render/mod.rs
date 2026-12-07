//! Equip screen ownership lives here.
//!
//! Window chrome and static captions remain present for the screen lifetime.
//! Replaceable roots isolate character, detail, comparison, and candidate data
//! resolved from authoritative memory and catalog reads.

mod comparison;
mod cursor;
mod header;
mod panels;
mod refresh;

pub(crate) use refresh::{refresh, EquipViewChange};

use super::{
    layout,
    state::{category_index, EquipMenuState},
};
use crate::art::MenuContext;
use crate::party::layers::PartyLayer;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    handles::{UiClippedTextStyle, UiCursorHandle, UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::{UiWindowId, UiWindowSurface},
    LifestreamUi, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_state::FF7Memory;

/// Owns Equip windows, replaceable roots, and cursors.
///
/// [`spawn`] produces these handles when the parent transition enters Equip.
/// [`crate::party::mounted::ActivePartyScreen`] owns them until the screen is
/// replaced.
#[derive(Debug)]
pub(crate) struct EquipMenuUi {
    /// Root owning every Equip window.
    pub(crate) screen: UiScreenHandle,
    /// Character and equipped-name window.
    pub header: UiWindowHandle,
    /// Selected-description window.
    pub(crate) description: UiWindowHandle,
    /// Materia-layout and growth window.
    pub(crate) materia: UiWindowHandle,
    /// Seven-row comparison window.
    pub(crate) comparison: UiWindowHandle,
    /// Candidate-list window.
    pub(crate) candidates: UiWindowHandle,
    /// Collapsed common command window.
    pub command: UiWindowHandle,
    /// Replaceable character and equipped-name root.
    pub(crate) header_content: UiWindowSurface,
    /// Replaceable description root.
    pub(crate) description_content: UiWindowSurface,
    /// Replaceable materia and growth root.
    pub(crate) materia_content: UiWindowSurface,
    /// Replaceable comparison root.
    pub(crate) comparison_content: UiWindowSurface,
    /// Replaceable candidate scrollbar root.
    pub(crate) candidate_content: UiWindowSurface,
    /// Replaceable candidate-name root that moves independently of the scrollbar.
    pub(crate) candidate_rows: UiWindowSurface,
    /// White candidate-name style clipped to the list viewport.
    pub(crate) candidate_text: UiClippedTextStyle,
    /// Category selector hand.
    pub(crate) category_cursor: UiCursorHandle,
    /// Candidate selector hand.
    pub(crate) candidate_cursor: UiCursorHandle,
    /// Equip-owned screen-local logical UI canvas for the candidate hand.
    pub(crate) candidate_cursor_canvas: UiCanvas,
    /// Candidate-hand depth in Bevy UI Z units on the foreground plane.
    pub(crate) candidate_cursor_z: f32,
}

/// Spawns the Equip screen at its settled geometry.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> EquipMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let colors = memory.window_corner_colors();
    let header = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        5,
        layout::header_rect(),
        colors,
    );
    let description = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        5,
        layout::description_rect(),
        colors,
    );
    let materia = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        4,
        layout::materia_rect(),
        colors,
    );
    let comparison = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        3,
        layout::comparison_rect(),
        colors,
    );
    let candidates = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        2,
        layout::candidates_rect(),
        colors,
    );
    let command = spawn_window(
        ctx.commands,
        ctx.ui,
        &screen,
        6,
        layout::command_rect(),
        colors,
    );
    let candidate_cursor_canvas = UiCanvas::new_child(
        candidates.surface.render_layers().clone(),
        240.0,
        screen.root,
    );
    let candidate_cursor_z = PartyLayer::Foreground.z();
    ctx.ui.label(
        ctx.commands,
        &command.surface,
        ctx.ui.text.game.menu.commands.equip,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    header::draw_static(ctx.commands, ctx.ui, &header.surface);
    let mounted = EquipMenuUi {
        header_content: ctx.ui.spawn_content(ctx.commands, &header.surface),
        description_content: ctx.ui.spawn_content(ctx.commands, &description.surface),
        materia_content: ctx.ui.spawn_content(ctx.commands, &materia.surface),
        comparison_content: ctx.ui.spawn_content(ctx.commands, &comparison.surface),
        candidate_content: ctx.ui.spawn_content(ctx.commands, &candidates.surface),
        candidate_rows: ctx.ui.spawn_content(ctx.commands, &candidates.surface),
        candidate_text: ctx
            .ui
            .clipped_text_style(FontColor::White, layout::CANDIDATE_LIST_CLIP_RECT),
        category_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &header.surface,
            (),
            layout::category_cursor(category_index(&state.category)),
            6.0,
        ),
        candidate_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &candidate_cursor_canvas,
            Visibility::Hidden,
            layout::candidate_cursor(0, 0),
            candidate_cursor_z,
        ),
        candidate_cursor_canvas,
        candidate_cursor_z,
        screen,
        header,
        description,
        materia,
        comparison,
        candidates,
        command,
    };
    refresh::draw_initial(ctx, &mounted, state, memory, catalog);
    mounted
}

/// Spawns an Equip window in a party-menu depth band.
///
/// `R` selects a typed rectangle coordinate space accepted by the UI framework.
fn spawn_window<R>(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    depth: u8,
    rect: R,
    colors: &lifestream_formats::WindowCornerColors,
) -> UiWindowHandle
where
    R: lifestream_ui::geometry::UiRectCoordinates,
{
    ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Party { depth },
        rect,
        WindowMode::Normal,
        colors,
        (),
    )
}

impl EquipMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, ui: &mut LifestreamUi) {
        ui.remove_clipped_text_style(&self.candidate_text);
        commands.entity(self.screen.root).despawn();
    }
}
