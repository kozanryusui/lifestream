//! Browser state retains file selection, decoded slots, and valid interaction phases.

use lifestream_app::game::save::{NativeFileStatus, NativeSaveFile};
use lifestream_ui::handles::{UiColorRectHandle, UiCursorHandle, UiScreenHandle, UiTextHandle};

use bevy::prelude::*;
use lifestream_formats::{PcSave, WindowCornerColors};
use lifestream_state::{
    CarryOverSelection, FF7Memory, PcSavePreview, PcSaveSlotIndex, SaveExtensionFile,
};

/// Owns the active browser until its host receives cancellation or gameplay handoff.
#[derive(Resource)]
pub struct SaveBrowser {
    /// Discovery status of file positions 0 through 9, refreshed on reads and writes.
    pub(super) available: [NativeFileStatus; 10],
    /// Host-selected behavior and surrounding panel palette.
    pub(super) mode: BrowserMode,
    /// Selected file column, constrained by navigation to 0 through 4.
    pub(super) column: u8,
    /// Selected file row, constrained by navigation to 0 or 1.
    pub(super) row: u8,
    /// Authoritative interaction and transition phase.
    pub(super) phase: Phase,
    /// Whether presentation must be rebuilt on the next draw.
    pub(super) dirty: bool,
    /// Whether a scroll settled this update and must consume remaining input.
    pub(super) settled: bool,
    /// Retained screen geometry, replaced only when presentation changes.
    pub(super) screen: Option<UiScreenHandle>,
    /// Black overlay retained independently of browser geometry.
    pub(super) overlay: UiColorRectHandle,
}

impl SaveBrowser {
    /// Allows scripted delivery only on an interactive page without a pending scroll.
    pub(crate) fn accepts_scripted_input(&self) -> bool {
        match &self.phase {
            Phase::Browsing(Page::Files) | Phase::ConfirmSave { .. } => true,
            Phase::Browsing(Page::Slots(list)) => matches!(list.scroll, Scroll::Idle),
            _ => false,
        }
    }
}

/// Selects confirmation behavior and host-owned presentation.
pub(super) enum BrowserMode {
    /// Title-hosted Continue owns its fades and destination handoff.
    Load,
    /// Title-hosted New Game+ lists qualifying slots and returns the carry-over choice.
    NewGamePlus,
    /// Gameplay hosts own fades and permission before opening Save.
    Save {
        /// Active game window colors captured at entry.
        colors: WindowCornerColors,
        /// Whether the browser draws its own title window at (476, 0). The main
        /// menu hosts Save with its command panel title at (508, 13) instead.
        standalone: bool,
    },
}

impl BrowserMode {
    /// Reports whether confirmation writes the selected slot.
    pub(super) fn is_save(&self) -> bool {
        matches!(self, Self::Save { .. })
    }

    /// Reports whether the browser draws its own title window and label.
    pub(super) fn draws_title(&self) -> bool {
        !matches!(
            self,
            Self::Save {
                standalone: false,
                ..
            }
        )
    }
}

/// Identifies a navigable browser page and owns its decoded data.
pub(super) enum Page {
    /// Displays all ten file positions.
    Files,
    /// Displays fifteen slots from a retained container.
    Slots(Box<SlotList>),
}

/// Expresses browser phases with the state needed to resume after operations.
pub(super) enum Phase {
    /// Host transitions block input while leaving the file grid visible.
    Hosted,
    /// Save confirmation retains the selected slot beneath a Yes/No prompt.
    ConfirmSave {
        /// Container and navigation retained until confirmation resolves.
        list: Box<SlotList>,
        /// Selected answer; Yes is initially selected.
        yes: bool,
        /// Elapsed real seconds used by the underlying cursor blink.
        seconds: f32,
    },
    /// A confirmed write retains the selected list until publication completes.
    Writing(Box<SlotList>),
    /// The New Game+ carry-over window edits its selection above the slot list.
    CarryOver(Box<CarryOver>),
    /// Covers the carry-over window before the host starts the new game.
    Starting {
        /// Choice handed to the host when the fade finishes.
        carry: Box<CarryOver>,
        /// Elapsed real seconds at the 60 Hz menu cadence.
        seconds: f32,
    },
    /// Reveals the file grid after entering from the title.
    Opening {
        /// Elapsed real seconds at the 60 Hz menu cadence.
        seconds: f32,
    },
    /// Accepts navigation and confirmation on the current page.
    Browsing(Page),
    /// Waits for the selected native file read.
    Reading,
    /// Covers the selected slot before destination setup begins.
    Loading {
        /// Retained preview and selection for failure recovery.
        list: Box<SlotList>,
        /// Elapsed real seconds at the 60 Hz menu cadence.
        seconds: f32,
    },
    /// Waits for the save service to finish destination setup under black.
    Pending(Box<SlotList>),
    /// The destination scene loaded and replaced the host; [`super::update::release_loaded`]
    /// removes the browser at the end of this update.
    Loaded,
    /// Shows a transient error before returning to its original page.
    Feedback {
        /// Navigation state preserved while input is blocked.
        page: Page,
        /// Player-facing message, without filesystem details.
        text: String,
        /// Elapsed real seconds used by the menu feedback clock.
        seconds: f32,
    },
    /// Covers the file grid before returning to title choices.
    Closing {
        /// Elapsed real seconds at the 60 Hz menu cadence.
        seconds: f32,
    },
    /// Reveals the initialized field while retaining input ownership.
    Reveal {
        /// Elapsed real seconds at the 60 Hz menu cadence.
        seconds: f32,
    },
}

/// Holds the selected New Game+ source and the carry-over window state.
pub(super) struct CarryOver {
    /// Slot list restored when the player cancels the window.
    pub(super) list: Box<SlotList>,
    /// Memory decoded from the selected slot.
    pub(super) source: FF7Memory,
    /// Categories the player activated.
    pub(super) selection: CarryOverSelection,
    /// Selected window row: the categories in display order, then `Start`.
    pub(super) cursor: usize,
    /// Window entities that cursor moves and toggles update in place.
    ///
    /// `None` until the next render draws the window; every redraw replaces it.
    pub(super) view: Option<CarryOverView>,
}

/// Holds the carry-over window entities that change without a redraw.
pub(super) struct CarryOverView {
    /// Category labels in display order.
    pub(super) labels: Vec<UiTextHandle>,
    /// Hand cursor of the window.
    pub(super) hand: UiCursorHandle,
    /// Cursor row that the hand points at.
    pub(super) shown_cursor: usize,
}

/// Stores a decodable preview or the reason a row cannot supply presentation.
pub(super) enum Preview {
    /// Occupancy marks the row empty, regardless of stale payload data.
    Empty,
    /// Presentation decoded independently of the full payload checksum.
    Saved(PcSavePreview),
    /// An occupied row contains malformed presentation data.
    Damaged,
}

/// Retains container bytes and bounded list navigation until returning to files.
pub(super) struct SlotList {
    /// Checked container identity selected in the file grid.
    pub(super) file: NativeSaveFile,
    /// Whether this source existed when read; false permits creation only.
    pub(super) existed: bool,
    /// Exact container used by both preview and confirmation.
    pub(super) save: PcSave,
    /// Side file read with the container.
    pub(super) extension: SaveExtensionFile,
    /// Container slot shown in each row; rows past its end show as empty.
    pub(super) slots: Vec<usize>,
    /// Fifteen decoded row presentations in row order.
    pub(super) previews: Vec<Preview>,
    /// First visible slot index, constrained to 0 through 12.
    pub(super) first: u8,
    /// Selected visible row, constrained to 0 through 2.
    pub(super) row: u8,
    /// Active one-row movement; paging does not animate.
    pub(super) scroll: Scroll,
}

impl SlotList {
    /// Returns the container slot of the selected row, if the row shows a slot.
    pub(super) fn selected_slot(&self) -> Option<PcSaveSlotIndex> {
        self.slots
            .get(usize::from(self.first + self.row))
            .and_then(|slot| PcSaveSlotIndex::new(*slot).ok())
    }
}

/// Represents a one-row scroll using native 17-pixel increments.
pub(super) enum Scroll {
    /// No row movement is in progress.
    Idle,
    /// An upward scroll starts at step -7 after decrementing the first index.
    Up {
        /// Elapsed seconds since the first rendered negative step.
        seconds: f32,
    },
    /// A downward scroll starts at step -1 before incrementing the first index.
    Down {
        /// Elapsed seconds since the first rendered negative step.
        seconds: f32,
    },
}

impl Scroll {
    /// Returns the signed native row offset in 17-pixel steps.
    pub(super) fn step(&self) -> i16 {
        match self {
            Self::Idle => 0,
            Self::Up { seconds } => -7 + ((*seconds * 60.0) as i16).min(7),
            Self::Down { seconds } => -1 - ((*seconds * 60.0) as i16).min(7),
        }
    }
}
