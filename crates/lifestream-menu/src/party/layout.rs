//! Party-menu geometry constants live here.
//!
//! Values are authored in the native `640x480` menu space and converted by the
//! UI toolkit to its `320x240` logical coordinate space.

use lifestream_ui::{UiPointHighRes, UiRectHighRes};

use std::time::Duration;

/// Duration of the four-window slide in real time.
pub(super) const WINDOW_SLIDE_DURATION: Duration = Duration::from_nanos(333_333_333);
/// Final party window rectangle in native menu pixels.
pub(super) fn party_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 24, 520, 422)
}
/// Off-screen opening party window rectangle in native menu pixels.
pub(super) fn party_start_rect() -> UiRectHighRes {
    UiRectHighRes::new(1842, 24, 520, 422)
}
/// Final command window rectangle in native menu pixels.
pub(super) fn command_rect() -> UiRectHighRes {
    UiRectHighRes::new(476, 0, 164, 312)
}
/// Off-screen opening command window rectangle in native menu pixels.
pub(super) fn command_start_rect() -> UiRectHighRes {
    UiRectHighRes::new(476, 600, 164, 312)
}
/// Final time-and-gil window rectangle in native menu pixels.
pub(super) fn time_rect() -> UiRectHighRes {
    UiRectHighRes::new(472, 348, 168, 72)
}
/// Off-screen opening time-and-gil window rectangle in native menu pixels.
pub(super) fn time_start_rect() -> UiRectHighRes {
    UiRectHighRes::new(-1370, 348, 168, 72)
}
/// Final location window rectangle in native menu pixels.
pub(super) fn location_rect() -> UiRectHighRes {
    UiRectHighRes::new(325, 420, 315, 58)
}
/// Off-screen opening location window rectangle in native menu pixels.
pub(super) fn location_start_rect() -> UiRectHighRes {
    UiRectHighRes::new(325, -588, 315, 58)
}
/// Returns the command cursor point for a label baseline in command-window-local native menu pixels.
pub(super) fn command_cursor_point(label_y: f32) -> UiPointHighRes {
    UiPointHighRes::new(-22, label_y + 5.0)
}
/// Returns the party cursor point in party-window-local high-resolution pixels.
pub(super) fn party_cursor_point(index: usize) -> UiPointHighRes {
    UiPointHighRes::new(0, 66.0 + 120.0 * index as f32)
}
/// Returns the selected Order source cursor point in party-window-local high-resolution pixels.
pub(super) fn order_source_cursor_point(index: usize) -> UiPointHighRes {
    UiPointHighRes::new(-5, 54.0 + 120.0 * index as f32)
}

/// Quit confirmation window, in high-resolution menu pixels.
pub(crate) const QUIT_CONFIRM_WINDOW: UiRectHighRes = UiRectHighRes::new(120, 120, 400, 240);

/// Save title window, in high-resolution menu pixels.
pub(crate) const SAVE_TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);

/// Full-screen Status window, in high-resolution menu pixels.
pub(crate) const STATUS_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 480);
