//! Window and clip rectangles of the item screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Item list window, in high-resolution menu pixels.
pub(crate) const LIST_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 94, 640, 386);

/// Command tabs window, in high-resolution menu pixels.
pub(crate) const TABS_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);

/// Description window, in high-resolution menu pixels.
pub(crate) const DESCRIPTION_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 51);

/// Item title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);

/// Item list text and icon clip area, in high-resolution menu pixels.
pub(crate) const LIST_CLIP_RECT: UiRectHighRes = UiRectHighRes::new(0, 102, 640, 372);

/// Item list scrollbar area, in high-resolution menu pixels.
pub(crate) const LIST_SCROLLBAR_RECT: UiRectHighRes = UiRectHighRes::new(618, 102, 17, 372);

/// Party target window, in high-resolution menu pixels.
pub(crate) const TARGETS_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 96, 300, 384);

/// Arrange popup window, in high-resolution menu pixels.
pub(crate) const ARRANGE_WINDOW: UiRectHighRes = UiRectHighRes::new(220, 26, 145, 227);
