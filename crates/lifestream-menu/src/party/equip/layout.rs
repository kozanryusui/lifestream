//! Equip native high-resolution geometry lives here.
//!
//! Every value uses the `640x480` menu coordinate space. Window-local helpers
//! subtract the owning window origin before passing positions to the UI
//! toolkit.

use lifestream_ui::{UiPointHighRes, UiRectHighRes};

/// Returns the character-header window rectangle in native menu pixels.
pub(crate) fn header_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 0, 640, 120)
}

/// Returns the description window rectangle in native menu pixels.
pub(crate) fn description_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 120, 640, 51)
}

/// Returns the materia-slot window rectangle in native menu pixels.
pub(crate) fn materia_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 163, 400, 111)
}

/// Returns the comparison window rectangle in native menu pixels.
pub(crate) fn comparison_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 257, 400, 223)
}

/// Returns the candidate-list window rectangle in native menu pixels.
pub(crate) fn candidates_rect() -> UiRectHighRes {
    UiRectHighRes::new(393, 163, 247, 317)
}

/// Returns the collapsed common command-panel rectangle in native menu pixels.
pub(crate) fn command_rect() -> UiRectHighRes {
    UiRectHighRes::new(476, 0, 164, 51)
}

/// Returns the category cursor point in header-window-local native pixels.
pub(crate) fn category_cursor(category: usize) -> UiPointHighRes {
    UiPointHighRes::new(207, 17.0 + category as f32 * 36.0)
}

/// Returns the candidate cursor point in screen-local native menu pixels.
pub(crate) fn candidate_cursor(selected: usize, first_visible: usize) -> UiPointHighRes {
    let visible_row = selected.saturating_sub(first_visible).min(7);
    UiPointHighRes::new(385, 197.0 + visible_row as f32 * 36.0)
}

/// Returns the candidate text point in candidate-window-local native pixels.
pub(crate) fn candidate_name(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(34, 30.0 + row as f32 * 36.0)
}

/// Returns a comparison label point in comparison-window-local native pixels.
pub(crate) fn comparison_label(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(53, 20.0 + row as f32 * 26.0)
}

/// Returns a comparison current-value point in comparison-window-local native pixels.
pub(crate) fn comparison_current(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(200, 26.0 + row as f32 * 26.0)
}

/// Returns a comparison arrow point in comparison-window-local native pixels.
pub(crate) fn comparison_arrow(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(247, 26.0 + row as f32 * 26.0)
}

/// Returns a comparison proposed-value point in comparison-window-local native pixels.
pub(crate) fn comparison_proposed(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(270, 26.0 + row as f32 * 26.0)
}

/// Candidate list text clip area, in high-resolution menu pixels.
pub(crate) const CANDIDATE_LIST_CLIP_RECT: UiRectHighRes = UiRectHighRes::new(316, 171, 324, 303);

/// Candidate list scrollbar area, relative to its window, in high-resolution menu pixels.
pub(crate) const CANDIDATE_SCROLLBAR_RECT: UiRectHighRes = UiRectHighRes::new(225, 8, 17, 303);

/// Materia slot strip backing, relative to its window, in high-resolution menu pixels.
pub(crate) const MATERIA_SLOT_BACKING_RECT: UiRectHighRes = UiRectHighRes::new(150, 21, 226, 24);
