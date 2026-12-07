//! Limit confirmation window rendering lives here.
//!
//! The parent renderer owns its lifetime. This window contains only the warning,
//! Yes/No labels, and the selected row; input and persistent writes live elsewhere.

use super::layout;
use lifestream_ui::{
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;

/// Draws the warning and selected confirmation row in native window-local pixels.
pub(super) fn spawn(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    colors: &WindowCornerColors,
    yes: bool,
) -> UiWindowHandle {
    let window = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Party { depth: 7 },
        layout::confirmation(),
        WindowMode::Normal,
        colors,
        (),
    );
    let game = ui.text.game;
    let [first, second, question] = game.limit.change_lines;
    for (label, x, y) in [
        (first, 14, 13),
        (second, 14, 47),
        (question, 14, 81),
        (game.limit.yes, 134, 116),
        (game.limit.no, 134, 141),
    ] {
        ui.label(
            commands,
            &window.surface,
            label,
            FontColor::White,
            UiPointHighRes::new(x, y),
            5.0,
            1.0,
        );
    }
    ui.hand_cursor(
        commands,
        &window.surface,
        (),
        UiPointHighRes::new(88, if yes { 120 } else { 146 }),
        6.0,
    );
    window
}
