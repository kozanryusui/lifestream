//! Materia native high-resolution geometry lives here.
//!
//! Every value uses the `640x480` menu coordinate space. Window-local points
//! subtract the owning window origin where required.

use lifestream_ui::{UiPointHighRes, UiRectHighRes};

/// Horizontal strip adjustment in native `640x480` menu pixels.
pub(crate) const SOCKET_X_OFFSET: i16 = 2;

/// Returns the character and equipment window rectangle in native menu pixels.
pub(crate) fn header_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 0, 640, 146)
}

/// Returns the selected-description window rectangle in native menu pixels.
pub(crate) fn description_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 146, 640, 51)
}

/// Returns the materia detail window rectangle in native menu pixels.
pub(crate) fn detail_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 189, 387, 291)
}

/// Returns the party materia stock window rectangle in native menu pixels.
pub(crate) fn stock_rect() -> UiRectHighRes {
    UiRectHighRes::new(380, 189, 260, 291)
}

/// Returns the collapsed common command-panel rectangle in native menu pixels.
pub(crate) fn command_rect() -> UiRectHighRes {
    UiRectHighRes::new(476, 0, 164, 51)
}

/// Returns the nested Check ability-list window rectangle in native menu pixels.
pub(crate) fn ability_list_rect() -> UiRectHighRes {
    UiRectHighRes::new(47, 343, 418, 120)
}

/// Returns the nested Check status window rectangle in native menu pixels.
pub(crate) fn ability_status_rect() -> UiRectHighRes {
    UiRectHighRes::new(465, 343, 115, 120)
}

/// Returns the Exchange selected-materia window rectangle in native menu pixels.
pub(crate) fn exchange_selected_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 0, 533, 51)
}

/// Returns the Exchange description window rectangle in native menu pixels.
pub(crate) fn exchange_description_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 51, 640, 52)
}

/// Returns the Exchange character-area window rectangle in native menu pixels.
pub(crate) fn exchange_characters_rect() -> UiRectHighRes {
    UiRectHighRes::new(0, 103, 380, 377)
}

/// Returns the Exchange stock window rectangle in native menu pixels.
pub(crate) fn exchange_stock_rect() -> UiRectHighRes {
    UiRectHighRes::new(380, 103, 260, 377)
}

/// Returns the Arrange popup rectangle in native menu pixels.
pub(crate) fn arrange_popup_rect() -> UiRectHighRes {
    UiRectHighRes::new(247, 36, 127, 120)
}

/// Returns the Trash confirmation rectangle in native menu pixels.
pub(crate) fn trash_confirmation_rect() -> UiRectHighRes {
    UiRectHighRes::new(93, 26, 373, 109)
}

/// Returns a socket cursor point in screen-local native menu pixels.
pub(crate) fn socket_cursor(row: usize, slot: usize) -> UiPointHighRes {
    UiPointHighRes::new(
        317.0 + f32::from(SOCKET_X_OFFSET) + slot as f32 * 28.0,
        62.0 + row as f32 * 51.0,
    )
}

/// Returns a header-command cursor point in screen-local native menu pixels.
pub(crate) fn header_cursor(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(240, 62.0 + row as f32 * 51.0)
}

/// Returns a stock cursor point in screen-local native menu pixels.
pub(crate) fn stock_cursor(visible_row: usize) -> UiPointHighRes {
    UiPointHighRes::new(362, 214.0 + visible_row as f32 * 26.0)
}

/// Exchange stock list scrollbar area, relative to its window, in high-resolution menu pixels.
pub(crate) const EXCHANGE_STOCK_SCROLLBAR_RECT: UiRectHighRes = UiRectHighRes::new(238, 6, 17, 365);

/// Exchange character list scrollbar area, relative to its window, in high-resolution menu pixels.
pub(crate) const EXCHANGE_CHARACTERS_SCROLLBAR_RECT: UiRectHighRes =
    UiRectHighRes::new(357, 6, 17, 365);

/// Stock list scrollbar area, relative to its window, in high-resolution menu pixels.
pub(crate) const STOCK_SCROLLBAR_RECT: UiRectHighRes = UiRectHighRes::new(238, 8, 17, 277);

/// Enemy Skill grid bevel, relative to the detail window, in high-resolution menu pixels.
pub(crate) const ENEMY_SKILL_GRID_RECT: UiRectHighRes = UiRectHighRes::new(40, 115, 300, 161);
