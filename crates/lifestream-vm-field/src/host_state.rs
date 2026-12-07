//! Host-fed input and VM-owned signal state.
//!
//! The field VM consumes two kinds of runtime state:
//!
//! - [`HostInput`]: the key state of the current tick, derived from the
//!   held keys that the [`crate::FieldHost`] reports at the tick start.
//! - [`VmSignals`]: completion latches observed by waits and cleared by VM policy.
//!
//! Completion signals such as dialog close and movie completion are stored
//! separately so the VM can manage their reset behavior. Camera scrolls and
//! fades report their state through [`crate::FieldHost::status`].

use crate::host::HeldFieldKeys;
use lifestream_types::WindowId;

/// Key state of the current VM tick, derived from the host's held keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostInput {
    /// Keys held during the current tick.
    pub(crate) key_state: u16,
    /// Keys pressed since the previous tick.
    pub(crate) key_on: u16,
    /// Keys released since the previous tick.
    pub(crate) key_off: u16,
    /// Held keys of the previous tick.
    previous_key_state: u16,
}

impl HostInput {
    /// Builds an empty key state.
    pub(crate) fn new() -> Self {
        Self {
            key_state: 0,
            key_on: 0,
            key_off: 0,
            previous_key_state: 0,
        }
    }

    /// Stores the keys held during this tick and derives the pressed and released keys.
    pub(crate) fn prepare_for_tick(&mut self, keys: HeldFieldKeys) {
        self.key_state = keys.bits();
        self.key_on = self.key_state & !self.previous_key_state;
        self.key_off = self.previous_key_state & !self.key_state;
        self.previous_key_state = self.key_state;
    }

    /// Clears one-frame key-edge input after each tick.
    pub(crate) fn reset_transient_flags(&mut self) {
        self.key_on = 0;
        self.key_off = 0;
    }
}

/// Internal VM-owned completion signals consumed by wait handling.
///
/// Every signal latches until a new request or its consumer clears it, so a
/// wait of a context that a higher-priority script preempts still sees it
/// when the context runs again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VmSignals {
    /// Movie completion latch for the latest `MOVIE` or abort-movie `MENU` request.
    pub(crate) movie_complete: bool,
    /// Menu completion latch for the latest menu request.
    pub(crate) menu_complete: bool,
    /// Battle completion latch for the latest `BATTLE` request.
    pub(crate) battle_complete: bool,
    /// Selection that the host reported for each window. Cleared when the
    /// `ASK` wait of the window takes it, when an `ASK` opens the window and
    /// when a window reset removes the window.
    pub(crate) ask_selections: [Option<u8>; WindowId::COUNT],
}

impl VmSignals {
    /// Builds an empty signal set.
    pub(crate) fn new() -> Self {
        Self {
            movie_complete: true,
            menu_complete: true,
            battle_complete: true,
            ask_selections: [None; WindowId::COUNT],
        }
    }
}
