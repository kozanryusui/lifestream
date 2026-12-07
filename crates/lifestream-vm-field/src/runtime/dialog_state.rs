//! Dialog text and dialog-window runtime state.

use lifestream_formats::common::text::{Field, Text};
use lifestream_types::WindowId;

/// VM-owned dialog storage for a loaded field.
#[derive(Debug)]
pub struct DialogState {
    /// Dialog text entries loaded from the field file.
    dialogs: Vec<Text<Field>>,
    /// Per-window open flags owned by VM dialog commands and host close notifications.
    ///
    /// A slot is open after the VM emits a message or choice command for its
    /// [`WindowId`]. The slot becomes closed when the host reports close
    /// completion, including `ASK` selection completion. This lets a later
    /// [`crate::wait_condition::GlobalWait::DialogClosed`] resolve after the
    /// player has already closed the window.
    open_windows: [bool; WindowId::COUNT],
}

impl DialogState {
    /// Builds dialog runtime state from the loaded field dialog vector.
    pub fn new(dialogs: Vec<Text<Field>>) -> Self {
        Self {
            dialogs,
            open_windows: [false; WindowId::COUNT],
        }
    }

    /// Returns a dialog entry by index.
    pub fn dialog(&self, id: u8) -> Option<&Text<Field>> {
        self.dialogs.get(usize::from(id))
    }

    /// Replaces the text of dialog `id`; an `id` out of range has no effect.
    pub fn replace_dialog(&mut self, id: u8, text: Text<Field>) {
        if let Some(dialog) = self.dialogs.get_mut(usize::from(id)) {
            *dialog = text;
        }
    }

    /// Marks a dialog window slot as open.
    pub fn mark_window_open(&mut self, window: &WindowId) {
        self.open_windows[window.as_index()] = true;
    }

    /// Marks a dialog window slot as closed.
    pub fn mark_window_closed(&mut self, window: &WindowId) {
        self.open_windows[window.as_index()] = false;
    }

    /// Returns whether a dialog window slot is awaiting host close completion.
    pub fn is_window_open(&self, window: &WindowId) -> bool {
        self.open_windows[window.as_index()]
    }
}
