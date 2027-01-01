//! Magic list navigation retains blank cells and clamps grid boundaries.

use super::state::MagicMenuState;
use crate::widgets::{BottomRow, ListShape, ScrollRule, TopRow};
use lifestream_app::player_input::PlayerInput;

/// Moves a row-major selector and starts a four-frame scroll when needed.
///
/// Magic shows three columns, Summon and Enemy Skill two; the window
/// shows seven rows.
pub(super) fn grid(input: &PlayerInput, state: &mut MagicMenuState, cell_count: usize) -> bool {
    let Some(list) = state.lists.get_mut(state.category) else {
        return false;
    };
    let shape = ListShape {
        count: cell_count,
        columns: if state.category == 0 { 3 } else { 2 },
        visible_rows: 7,
        page: Some(if state.category == 0 { 21 } else { 14 }),
        horizontal: true,
        horizontal_first: false,
        top: TopRow::Stay,
        bottom: BottomRow::KeepColumn,
    };
    let Some(previous) = list.navigate(input, &shape) else {
        return false;
    };
    let first = list.first;
    state.scroll.start(previous, first, ScrollRule::AnyChange);
    true
}
