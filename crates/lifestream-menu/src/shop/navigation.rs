//! Shop selector movement helpers live here.
//!
//! These functions consume semantic input edges and mutate wrapping selectors
//! and quantities without depending on shop rendering. The scrolled lists use
//! [`crate::widgets::ScrollList`].

use lifestream_app::player_input::{InputButton, PlayerInput};

/// Moves a wrapping horizontal selector.
pub(super) fn horizontal(input: &PlayerInput, value: &mut usize, count: usize) -> bool {
    if count == 0 {
        return false;
    }
    let old = *value;
    if input.was_pressed_or_repeated(InputButton::Left) {
        *value = (*value + count - 1) % count;
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        *value = (*value + 1) % count;
    }
    *value != old
}

/// Changes a quantity between one and `maximum` item units.
pub(super) fn quantity(input: &PlayerInput, value: &mut u8, maximum: u8) -> bool {
    let old = *value;
    if input.was_pressed_or_repeated(InputButton::Left) {
        *value = value.saturating_sub(1).max(1);
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        *value = value.saturating_add(1).min(maximum.max(1));
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        *value = value.saturating_sub(10).max(1);
    } else if input.was_pressed_or_repeated(InputButton::Up) {
        *value = value.saturating_add(10).min(maximum.max(1));
    }
    *value != old
}
