//! Item navigation preserves blank inventory and key-item positions.

use super::list::key_cells;
use super::state::{ArrangeChoice, ItemFocus, ItemMenuState};
use crate::widgets::{BottomRow, ListShape, ScrollRule, TopRow};
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_state::FF7Memory;

/// Moves the active selector and starts four native frames of scrolling when needed.
///
/// The key item grid has [`key_cells`] cells, so listed extension items are reachable.
pub(super) fn navigate(input: &PlayerInput, state: &mut ItemMenuState, memory: &FF7Memory) -> bool {
    let up = input.was_pressed_or_repeated(InputButton::Up);
    let down = input.was_pressed_or_repeated(InputButton::Down);
    let left = input.was_pressed_or_repeated(InputButton::Left);
    let right = input.was_pressed_or_repeated(InputButton::Right);
    match state.focus {
        ItemFocus::Tabs => {
            if !left && !right {
                return false;
            }
            state.tab = (state.tab + if left { 2 } else { 1 }) % 3;
            return true;
        }
        ItemFocus::Arrange | ItemFocus::Targets { .. } => {
            if !up && !down {
                return false;
            }
            if matches!(state.focus, ItemFocus::Arrange) {
                let index = (state.arrange.index() + if up { 7 } else { 1 }) % 8;
                if let Some(choice) = ArrangeChoice::ALL.get(index) {
                    state.arrange = choice.clone();
                }
            } else {
                state.target = (state.target + if up { 2 } else { 1 }) % 3;
            }
            return true;
        }
        _ => {}
    }
    let (list, columns, count) = match state.focus {
        ItemFocus::Keys => (&mut state.keys, 2, key_cells(memory)),
        ItemFocus::Customize => (&mut state.customize, 1, 320),
        _ => (&mut state.inventory, 1, 320),
    };
    let shape = ListShape {
        count,
        columns,
        visible_rows: 10,
        page: Some(columns * 10),
        horizontal: columns == 2,
        horizontal_first: false,
        top: TopRow::Clamp,
        bottom: BottomRow::KeepColumn,
    };
    let Some(previous) = list.navigate(input, &shape) else {
        return false;
    };
    let first = list.first;
    state.scroll.start(previous, first, ScrollRule::OneRow);
    true
}
