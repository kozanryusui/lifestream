//! Window and clip rectangles of the party select screen.
//!
//! Values are authored in the native `640x480` menu space.

use lifestream_ui::UiRectHighRes;

/// Instruction window, in high-resolution menu pixels.
pub(crate) const HELP_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);

/// Current party window, in high-resolution menu pixels.
pub(crate) const PARTY_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 307, 429);

/// Selected character summary window, in high-resolution menu pixels.
pub(crate) const INSPECTION_WINDOW: UiRectHighRes = UiRectHighRes::new(307, 51, 333, 120);

/// Reserve character grid window, in high-resolution menu pixels.
pub(crate) const RESERVE_WINDOW: UiRectHighRes = UiRectHighRes::new(307, 163, 333, 317);

/// PHS or Reform title window, in high-resolution menu pixels.
pub(crate) const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);
