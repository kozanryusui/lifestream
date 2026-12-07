//! Window and clip rectangles of the config screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Window-color preview window, in high-resolution menu pixels.
pub(crate) const COLOR_PREVIEW_WINDOW: UiRectHighRes = UiRectHighRes::new(264, 60, 102, 51);

/// Selected-corner color swatch window, in high-resolution menu pixels.
pub(crate) const CORNER_SWATCH_WINDOW: UiRectHighRes = UiRectHighRes::new(392, 59, 51, 51);

/// RGB component slider popup window, in high-resolution menu pixels.
pub(crate) const COLOR_COMPONENT_WINDOW: UiRectHighRes = UiRectHighRes::new(264, 113, 368, 92);

/// Music and effects volume popup window, in high-resolution menu pixels.
pub(crate) const SOUND_VOLUME_WINDOW: UiRectHighRes = UiRectHighRes::new(264, 113, 314, 92);

/// Top header window, in high-resolution menu pixels.
pub(crate) const HEADER_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);

/// Settings list window, in high-resolution menu pixels.
pub(crate) const SETTINGS_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 429);

/// Config title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);
