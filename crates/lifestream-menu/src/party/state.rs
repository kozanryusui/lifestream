//! Party-menu interaction state lives here.
//!
//! [`PartyMenuSession`] owns internal transitions, retained Main selection, and
//! state for the active screen. Savemap-backed command availability and
//! character information remain authoritative in memory.

use super::command::PARTY_MENU_COMMANDS;

use bevy::prelude::*;
use lifestream_state::{ActivePartySlot, FF7Memory, PartyMenuCommand, PartyMenuStatus};

/// Identifies the screen requested by an internal party-menu transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PartyDestination {
    /// Opens native Save without character selection.
    Save,
    /// Opens Config without character selection.
    Config,
    /// Opens Item without character selection.
    Item,
    /// Opens Magic for an occupied party slot.
    Magic {
        /// Party slot retained while the screen is open.
        party_slot: ActivePartySlot,
    },
    /// Opens Status for an occupied party slot.
    Status {
        /// Party slot retained while the screen is open.
        party_slot: ActivePartySlot,
    },
    /// Opens party and reserve selection.
    Phs,
    /// Returns to the top-level party screen.
    Main,
    /// Opens Limit for an occupied active-party slot.
    Limit {
        /// Active-party slot selected before the transition starts.
        party_slot: ActivePartySlot,
    },
    /// Opens Equip for an occupied active-party slot.
    Equip {
        /// Active-party slot selected before the transition starts.
        party_slot: ActivePartySlot,
    },
    /// Opens Materia for an occupied active-party slot.
    Materia {
        /// Active-party slot selected before the transition starts.
        party_slot: ActivePartySlot,
    },
}

/// Tracks ownership of the common black-overlay transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PartyTransitionPhase {
    /// The active screen accepts input.
    Idle,
    /// The active screen is fading to black.
    Outbound {
        /// Screen activated when the overlay becomes opaque.
        destination: PartyDestination,
    },
    /// The destination screen is fading in from black.
    Inbound,
}

/// Identifies the current top-menu input focus.
/// Choice of the Quit confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuitChoice {
    /// Quits to the desktop.
    Yes,
    /// Returns to the command list.
    No,
    /// Ends the game and opens the main screen.
    MainScreen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PartyMenuFocus {
    /// Quit confirmation owns input until a choice is accepted or cancelled.
    Quit {
        /// Selected choice; each opening starts with No.
        choice: QuitChoice,
    },
    /// The command list accepts input.
    Commands,
    /// A character-targeting command is selecting an active party slot.
    PartyTarget {
        /// Command that will receive the selected party slot.
        command: PartyMenuCommand,
    },
    /// Order mode is selecting a source or destination slot.
    Order {
        /// Selected source slot, or [`None`] before source confirmation.
        source: Option<ActivePartySlot>,
    },
}

/// Tracks panel animation progress without contradictory open/close flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MainPhase {
    /// Waits for the opening panels.
    Opening {
        /// Number of panel completion messages still expected, at most four.
        remaining: usize,
    },
    /// Accepts input after all opening panels finish.
    Interactive,
    /// Waits for the closing panels before returning to the field.
    Closing {
        /// Number of panel completion messages still expected, at most four.
        remaining: usize,
    },
}

/// Stores top-menu state retained while submenus are active.
#[derive(Debug, Clone)]
pub(super) struct PartyMainState {
    /// Blocks Main input after Quit dismissal until Confirm and Cancel are released.
    pub(super) quit_input_latched: bool,
    /// Command selected by the top-menu selector.
    pub(super) selected_command: PartyMenuCommand,
    /// Zero-based active-party selector slot in the `0..=2` range.
    pub(super) party_index: usize,
    /// Input focus that determines confirmation and cancellation behavior.
    pub(super) focus: PartyMenuFocus,
    /// Panel lifecycle authoritative until opening or closing animations complete.
    pub(super) phase: MainPhase,
}

/// Owns logical state for a paused party-menu session.
///
/// The parent menu inserts this resource when Main mounts. Party input and
/// transition systems mutate it until closing removes the resource.
#[derive(Resource, Debug)]
pub(crate) struct PartyMenuSession {
    /// Save Crystal requests closing Main after its return transition settles.
    pub(super) close_after_return: bool,
    /// Internal transition phase that gates both top-menu and submenu input.
    pub(super) transition: PartyTransitionPhase,
    /// Top-menu selection retained while a submenu is active.
    pub(super) main: PartyMainState,
}

impl PartyMenuSession {
    /// Reports that Main is finishing the session's closing slide.
    pub(crate) fn is_closing(&self) -> bool {
        matches!(self.main.phase, MainPhase::Closing { .. })
    }
    /// Builds session state from the first visible command and occupied party slot.
    /// The party selector remains at slot `0` when the active party is empty.
    pub(crate) fn new(memory: &FF7Memory) -> Self {
        let mut selected_command = PartyMenuCommand::Item;
        for command in &PARTY_MENU_COMMANDS {
            if memory.menu_status(command) != PartyMenuStatus::Hidden {
                selected_command = *command;
                break;
            }
        }
        let mut party_index = 0;
        for index in 0..3 {
            if memory
                .active_party_character(&party_slot_at(index))
                .is_some()
            {
                party_index = index;
                break;
            }
        }
        Self {
            close_after_return: false,
            transition: PartyTransitionPhase::Idle,
            main: PartyMainState {
                quit_input_latched: false,
                selected_command,
                party_index,
                focus: PartyMenuFocus::Commands,
                phase: MainPhase::Opening { remaining: 4 },
            },
        }
    }

    /// Reports whether settled party screens accept input.
    pub(crate) fn accepts_menu_input(&self) -> bool {
        self.transition == PartyTransitionPhase::Idle && self.main.phase == MainPhase::Interactive
    }
}

/// Returns the active-party slot at a zero-based selector row.
pub(super) fn party_slot_at(index: usize) -> ActivePartySlot {
    match index % 3 {
        0 => ActivePartySlot::First,
        1 => ActivePartySlot::Second,
        _ => ActivePartySlot::Third,
    }
}

/// Returns the row of the all-members cursor `elapsed` seconds after its focus starts.
///
/// The cursor steps through the occupied party rows, one row per frame at
/// 60 frames per second; empty rows are skipped.
pub(super) fn all_members_row(memory: &FF7Memory, elapsed: f32) -> usize {
    let rows: Vec<usize> = (0..3)
        .filter(|row| {
            memory
                .active_party_character(&party_slot_at(*row))
                .is_some()
        })
        .collect();
    let frame = (elapsed * 60.0) as usize;
    rows.get(frame % rows.len().max(1)).copied().unwrap_or(0)
}
