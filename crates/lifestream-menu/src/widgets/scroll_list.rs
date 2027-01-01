//! Moves a selection through a scrolled list or grid of menu cells.
//!
//! A [`ScrollList`] holds the selected cell and the first visible row. A
//! [`ListShape`] describes the cells and the movement rules of a screen; the
//! screens of the original differ in these rules:
//!
//! | Rule | Field | Choices |
//! | --- | --- | --- |
//! | Up in the first row | [`ListShape::top`] | stay, or move to cell 0 |
//! | Down in the last row | [`ListShape::bottom`] | stay in the column, or move to the last cell |
//! | Left and Right | [`ListShape::horizontal`] | move by one cell, or do nothing |
//! | Diagonal presses | [`ListShape::horizontal_first`] | Left and Right win, or Up and Down win |
//! | Page buttons | [`ListShape::page`] | cells per jump, or no jump |
//!
//! [`RowScroll`] plays the four-frame row transition of the Item and Magic
//! screens after the first visible row changes.

use lifestream_app::player_input::{InputButton, PlayerInput};

/// Selects where Up moves from the first row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopRow {
    /// Keeps the selection.
    Stay,
    /// Moves to cell 0.
    Clamp,
}

/// Selects where Down moves from the last row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BottomRow {
    /// Moves to the last row of the same column, or stays.
    KeepColumn,
    /// Moves to the last cell.
    LastCell,
}

/// Describes the cells of a list and its movement rules.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListShape {
    /// Cells, including empty ones; an empty list ignores input.
    pub(crate) count: usize,
    /// Cells per row; must be at least 1.
    pub(crate) columns: usize,
    /// Rows that the window shows.
    pub(crate) visible_rows: usize,
    /// Cells that a page button skips; `None` ignores the page buttons.
    pub(crate) page: Option<usize>,
    /// Whether Left and Right move by one cell.
    pub(crate) horizontal: bool,
    /// Whether Left and Right win over Up and Down in the same frame.
    pub(crate) horizontal_first: bool,
    /// Movement of Up from the first row.
    pub(crate) top: TopRow,
    /// Movement of Down from the last row.
    pub(crate) bottom: BottomRow,
}

/// Holds the selected cell and the first visible row of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScrollList {
    /// Selected cell index.
    pub(crate) selected: usize,
    /// First visible row.
    pub(crate) first: usize,
}

impl ScrollList {
    /// Moves the selection by the pressed or repeated buttons and keeps it visible.
    ///
    /// Returns the previous first visible row when the selection moved, and
    /// `None` when it stayed.
    pub(crate) fn navigate(&mut self, input: &PlayerInput, shape: &ListShape) -> Option<usize> {
        if shape.count == 0 {
            return None;
        }
        let pressed = |button| input.was_pressed_or_repeated(button);
        let columns = shape.columns;
        let selected = self.selected;
        let vertical = if pressed(InputButton::Up) {
            Some(match shape.top {
                TopRow::Stay if selected < columns => selected,
                _ => selected.saturating_sub(columns),
            })
        } else if pressed(InputButton::Down) {
            Some(self.down(shape, columns))
        } else {
            None
        };
        let horizontal = if !shape.horizontal {
            None
        } else if pressed(InputButton::Left) {
            Some(selected.saturating_sub(1))
        } else if pressed(InputButton::Right) {
            Some((selected + 1).min(shape.count - 1))
        } else {
            None
        };
        let direction = match shape.horizontal_first {
            true => horizontal.or(vertical),
            false => vertical.or(horizontal),
        };
        let previous = self.first;
        let destination = if let Some(cell) = direction {
            cell
        } else {
            // Move the window by whole rows so a partial last page keeps
            // the cursor in its visible row and column where possible.
            let rows = shape.page? / columns;
            let last = shape
                .count
                .div_ceil(columns)
                .saturating_sub(shape.visible_rows);
            let first = if pressed(InputButton::PagePrevious) {
                previous.saturating_sub(rows)
            } else if pressed(InputButton::PageNext) {
                (previous + rows).min(last)
            } else {
                return None;
            };
            let offset = selected.saturating_sub(previous * columns);
            self.first = first;
            (first * columns + offset).min(shape.count - 1)
        };
        if destination == selected {
            return None;
        }
        self.selected = destination;
        self.keep_visible(shape);
        Some(previous)
    }

    /// Returns the cell `step` cells after the selection, limited by the bottom rule.
    fn down(&self, shape: &ListShape, step: usize) -> usize {
        let limit = match shape.bottom {
            BottomRow::KeepColumn => {
                shape.count.saturating_sub(shape.columns) + self.selected % shape.columns
            }
            BottomRow::LastCell => shape.count - 1,
        };
        (self.selected + step).min(limit)
    }

    /// Moves the first visible row so that the selected row is visible.
    pub(crate) fn keep_visible(&mut self, shape: &ListShape) {
        let row = self.selected / shape.columns;
        if row < self.first {
            self.first = row;
        } else if row >= self.first + shape.visible_rows {
            self.first = row + 1 - shape.visible_rows;
        }
    }
}

/// Selects which first-row changes play the row transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollRule {
    /// Plays only for a change of one row.
    OneRow,
    /// Plays for every change.
    AnyChange,
}

/// Plays the four-frame row transition after the first visible row changes.
///
/// Input waits while the transition runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RowScroll {
    /// Remaining seconds of the transition.
    pub(crate) seconds: f32,
    /// Row offset sign relative to the destination row: 1 down, -1 up.
    pub(crate) direction: f32,
}

impl RowScroll {
    /// Starts the transition from the previous first visible row to `first`.
    pub(crate) fn start(&mut self, previous: usize, first: usize, rule: ScrollRule) {
        let plays = match rule {
            ScrollRule::OneRow => first.abs_diff(previous) == 1,
            ScrollRule::AnyChange => first != previous,
        };
        if plays {
            self.direction = if first > previous { 1.0 } else { -1.0 };
            // Four native 60 Hz frames.
            self.seconds = 4.0 / 60.0;
        }
    }

    /// Returns whether the transition runs.
    pub(crate) fn running(&self) -> bool {
        self.seconds > 0.0
    }

    /// Returns the remaining 60 Hz frames of the transition, rounded up.
    pub(crate) fn frames(&self) -> f32 {
        (self.seconds * 60.0).ceil()
    }

    /// Returns the row offset in remaining frames: positive while moving down.
    pub(crate) fn offset(&self) -> f32 {
        self.direction * self.frames()
    }

    /// Advances the transition by `delta` real seconds.
    ///
    /// Returns whether the remaining frame count changed, so the list redraws.
    pub(crate) fn advance(&mut self, delta: f32) -> bool {
        let previous = self.frames();
        self.seconds = (self.seconds - delta).max(0.0);
        previous != self.frames()
    }
}
