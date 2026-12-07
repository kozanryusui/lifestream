//! Limit selectors and message lifetime live here.
//!
//! Persistent learned attacks, selected level, and gauge remain in memory.
//! This state retains only the active character and transient interaction.

use lifestream_formats::LimitLevel;
use lifestream_state::ActivePartySlot;

/// Identifies the root command retained while its nested selector is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LimitCommand {
    /// Selects the character's active Limit level.
    Set,
    /// Inspects learned attack descriptions without changing memory.
    Check,
}

/// Identifies the input focus within Limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LimitFocus {
    /// Selects Set or Check and accepts party cycling.
    Root,
    /// Selects a level in the wrapping two-column grid.
    Levels,
    /// Inspects an attack within the selected level.
    Attacks {
        /// Zero-based ordinal among learned, defined attacks.
        selected: usize,
    },
    /// Confirms a level change, initially selecting No.
    Confirmation {
        /// Whether the Yes row is selected.
        yes: bool,
    },
}

/// Owns selectors while the party session displays Limit.
#[derive(Debug)]
pub(crate) struct LimitMenuState {
    /// Occupied menu-party slot selected by Main or shoulder input.
    pub(super) party_slot: ActivePartySlot,
    /// Root command retained during nested selection.
    pub(super) command: LimitCommand,
    /// Current input focus, gated by the parent transition and message.
    pub(super) focus: LimitFocus,
    /// Selected level, reset to the first level on entry to either grid.
    pub(super) level: LimitLevel,
    /// Elapsed message time in seconds; presence blocks ordinary input.
    pub(super) message_seconds: Option<f32>,
}

impl LimitMenuState {
    /// Allows scripted selection after the feedback window finishes closing.
    pub(crate) fn accepts_scripted_input(&self) -> bool {
        self.message_seconds.is_none()
    }

    /// Opens Limit at Set for the selected occupied party slot.
    pub(crate) fn new(party_slot: ActivePartySlot) -> Self {
        Self {
            party_slot,
            command: LimitCommand::Set,
            focus: LimitFocus::Root,
            level: LimitLevel::First,
            message_seconds: None,
        }
    }
}
