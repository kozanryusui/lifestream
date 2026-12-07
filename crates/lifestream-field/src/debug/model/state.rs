//! Field-model entity debug selection state lives here.
//!
//! The state persists pins while its list is closed and resets at field-load
//! boundaries through the owning menu systems.

use bevy::prelude::*;

/// Field-local display state for the field-model entity debug menu.
#[derive(Resource, Debug, Default, Clone)]
pub(in crate::debug) struct ModelEntityDebugDisplayState {
    /// Whether the model list is open and captures gameplay input.
    open: bool,
    /// Selected row in ascending field-model slot order.
    selected: usize,
    /// Pinned field-model slots shown while the list is closed.
    pinned: Vec<usize>,
}

impl ModelEntityDebugDisplayState {
    /// Toggles the model list open state.
    pub(super) fn toggle_open(&mut self) {
        self.open = !self.open;
    }

    /// Closes the list while retaining pinned models.
    pub(in crate::debug) fn close(&mut self) {
        self.open = false;
    }

    /// Returns whether the list captures gameplay input.
    pub(in crate::debug) fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the selected model row.
    pub(super) fn selected(&self) -> usize {
        self.selected
    }

    /// Returns pinned field-model slots.
    pub(super) fn pinned(&self) -> &[usize] {
        &self.pinned
    }

    /// Clamps selection to the available model count.
    pub(super) fn clamp_selection(&mut self, model_count: usize) {
        if model_count == 0 {
            self.selected = 0;
        } else if self.selected >= model_count {
            self.selected = model_count.saturating_sub(1);
        }
    }

    /// Moves selection upward with wraparound.
    pub(super) fn select_previous(&mut self, model_count: usize) {
        if model_count == 0 {
            self.selected = 0;
        } else if self.selected == 0 {
            self.selected = model_count.saturating_sub(1);
        } else {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Moves selection downward with wraparound.
    pub(super) fn select_next(&mut self, model_count: usize) {
        if model_count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = self.selected.saturating_add(1);
        if self.selected >= model_count {
            self.selected = 0;
        }
    }

    /// Pins or unpins a field-model slot.
    pub(super) fn toggle_pin(&mut self, model_id: usize) {
        if let Some(index) = self.pinned.iter().position(|pinned| *pinned == model_id) {
            self.pinned.remove(index);
        } else {
            self.pinned.push(model_id);
        }
    }

    /// Returns whether a field-model slot is pinned.
    pub(super) fn is_pinned(&self, model_id: usize) -> bool {
        self.pinned.contains(&model_id)
    }
}
