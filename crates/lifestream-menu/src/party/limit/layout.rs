//! Limit geometry uses native `640x480` menu pixels.
//!
//! The UI toolkit converts these coordinates to logical `320x240` pixels.

use lifestream_formats::LimitLevel;
use lifestream_ui::{canvas::UiCanvas, LifestreamUi};
use lifestream_ui::{UiPointHighRes, UiRectHighRes};

/// Header, help, and learned-attack window rectangles in native menu pixels.
pub(super) const PANELS: [(i16, i16, u16, u16); 3] =
    [(0, 0, 640, 120), (0, 120, 640, 51), (0, 163, 640, 317)];

/// Returns the confirmation rectangle in native menu pixels.
pub(super) fn confirmation() -> UiRectHighRes {
    UiRectHighRes::new(163, 62, 315, 178)
}

/// Returns a grid cursor point in screen-local native menu pixels.
pub(super) fn level_cursor(level: &LimitLevel, check: bool) -> UiPointHighRes {
    UiPointHighRes::new(
        292.0 * (level.index() % 2) as f32,
        201.0 + f32::from(check) + 137.0 * (level.index() / 2) as f32,
    )
}

/// Returns the X of the Check command in native menu pixels.
///
/// The command keeps its position of `417` until the Set label and the hand
/// between the commands need more room.
pub(super) fn check_command_x(ui: &LifestreamUi, canvas: &UiCanvas) -> f32 {
    let set_width = ui.label_width(canvas, ui.text.game.limit.set) * 2.0;
    417.0_f32.max(337.0 + set_width + 44.0)
}
