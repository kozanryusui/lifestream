//! Window and clip rectangles of the options screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Top header window, in high-resolution menu pixels.
pub(crate) const HEADER_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);

/// Settings list window, in high-resolution menu pixels.
pub(crate) const SETTINGS_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 429);

/// Options title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);
