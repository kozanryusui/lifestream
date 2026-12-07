//! Retains battle drop selection and cursor navigation.
//!
//! The result controller creates selection from the retained reward proposal.
//! Presentation reads the cursor and selected rows; successful inventory credit
//! retires selection with the battle scene.

use bevy::prelude::*;

/// Owns selected rows and cursor focus until result completion.
#[derive(Component, Debug)]
pub(crate) struct DropSelection {
    /// Result-owned flags aligned with the proposal's drop rows; forced rows
    /// start and stay set, the others start clear.
    pub selected: Vec<bool>,
    /// Rows that the player cannot deselect, such as randomizer checks;
    /// aligned with [`Self::selected`].
    forced: Vec<bool>,
    /// Result-owned cursor position: zero takes all, rows occupy 1..=count, last continues.
    pub cursor: usize,
    /// Failed proposal row whose capacity message remains until selection changes.
    pub capacity: Option<usize>,
}

impl DropSelection {
    /// Starts on Take All when drops exist, otherwise on Continue, with the
    /// forced rows selected.
    pub(super) fn new(forced: Vec<bool>) -> Self {
        Self {
            selected: forced.clone(),
            cursor: if forced.is_empty() { 1 } else { 0 },
            capacity: None,
            forced,
        }
    }

    /// Moves focus through present drop rows and the surrounding actions.
    pub(super) fn navigate(&mut self, forward: bool) {
        let last = self.selected.len() + 1;
        if self.selected.is_empty() {
            self.cursor = last;
        } else if forward {
            self.cursor = if self.cursor >= last {
                0
            } else {
                self.cursor + 1
            };
        } else {
            self.cursor = if self.cursor == 0 {
                last
            } else {
                self.cursor - 1
            };
        }
    }

    /// Selects all rows or toggles the focused drop before inventory insertion;
    /// forced rows stay selected.
    pub(super) fn choose(&mut self) {
        if self.cursor == 0 {
            self.selected.fill(true);
            self.cursor = self.selected.len() + 1;
        } else if let Some(selected) = self.selected.get_mut(self.cursor - 1) {
            *selected = !*selected || self.forced.get(self.cursor - 1) == Some(&true);
        }
        self.capacity = None;
    }
}
