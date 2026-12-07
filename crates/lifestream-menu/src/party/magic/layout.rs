//! Window and clip rectangles of the magic screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Character header window, in high-resolution menu pixels.
pub(crate) const HEADER_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 163);

/// Description window, in high-resolution menu pixels.
pub(crate) const DESCRIPTION_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 163, 640, 51);

/// Ability list window, in high-resolution menu pixels.
pub(crate) const LIST_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 206, 640, 274);

/// Magic title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);

/// Ability list text clip area, in high-resolution menu pixels.
pub(crate) const LIST_CLIP_RECT: UiRectHighRes = UiRectHighRes::new(0, 215, 640, 259);

/// Ability list scrollbar area, in high-resolution menu pixels.
pub(crate) const LIST_SCROLLBAR_RECT: UiRectHighRes = UiRectHighRes::new(618, 215, 17, 259);

/// Category command window (Magic, Summon, Enemy Skill), in high-resolution menu pixels.
pub(crate) const CATEGORY_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 43, 164, 120);

/// MP cost details window, in high-resolution menu pixels.
pub(crate) const DETAILS_WINDOW: UiRectHighRes = UiRectHighRes::new(498, 43, 142, 120);

/// Party target window, in high-resolution menu pixels.
pub(crate) const TARGETS_WINDOW: UiRectHighRes = UiRectHighRes::new(167, 107, 293, 366);

/// Ability name window of the target selection, in high-resolution menu pixels.
pub(crate) const TARGET_ABILITY_WINDOW: UiRectHighRes = UiRectHighRes::new(321, 64, 154, 51);
