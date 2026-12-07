//! Window and clip rectangles of the save browser screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Help text window, in high-resolution menu pixels.
pub(crate) const HELP_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);

/// Save or Load title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);

/// Save file number window, in high-resolution menu pixels.
pub(crate) const SLOT_NUMBER_WINDOW: UiRectHighRes = UiRectHighRes::new(333, 0, 144, 51);

/// Preview rows clip area, in high-resolution menu pixels.
pub(crate) const ROWS_CLIP_RECT: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 411);

/// New Game+ carry-over window, in high-resolution menu pixels.
pub(crate) const CARRY_OVER_WINDOW: UiRectHighRes = UiRectHighRes::new(180, 70, 280, 305);

/// Overwrite confirmation window, in high-resolution menu pixels.
pub(crate) const SAVE_CONFIRM_WINDOW: UiRectHighRes = UiRectHighRes::new(153, 190, 335, 101);
