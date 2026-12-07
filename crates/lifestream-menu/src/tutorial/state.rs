//! Tutorial state retains logical ticks and a pending input delivery.

use bevy::prelude::*;
use lifestream_app::player_input::InputButton;
use lifestream_formats::common::text::Character;
use std::collections::VecDeque;

/// Engine-owned tutorial operations use semantic buttons and decoded characters.
pub(super) enum Instruction {
    /// Counts 60 Hz intervals before the next instruction poll.
    Wait(
        /// Resource-defined delay in 60 Hz ticks.
        u16,
    ),
    /// Delivers a semantic pulse to the active screen.
    Pulse(
        /// Semantic control selected by the program.
        InputButton,
    ),
    /// Opens a positioned caption.
    Caption(
        /// Decoded characters owned by the tutorial resource.
        Vec<Character>,
    ),
    /// Changes the next caption origin in native menu pixels.
    Position(
        /// Horizontal origin in native menu pixels.
        u16,
        /// Vertical origin in native menu pixels.
        u16,
    ),
    /// Disables injection while the menu finishes closing.
    End,
    /// Consumes an eligible tick without changing delay.
    Noop,
}

/// Owns scripted input from field launch through party-menu cleanup.
#[derive(Resource)]
pub(crate) struct TutorialSession {
    /// Remaining validated instructions, consumed only on eligible logical ticks.
    pub(super) program: VecDeque<Instruction>,
    /// Delay in whole 60 Hz ticks before instruction eligibility.
    pub(super) delay: u16,
    /// Accumulated interpreter ticks not yet consumed at an input boundary.
    pub(super) budget: f64,
    /// Real-time presentation ticks, independent of interpreter catch-up.
    pub(super) frame: u64,
    /// Fractional presentation ticks retained across rendered updates.
    pub(super) fraction: f64,
    /// Next caption origin in native menu pixels.
    pub(super) position: (u16, u16),
    /// Interpreter phase retains pending input and caption ownership through waits.
    pub(super) phase: PlaybackPhase,
}

/// Expresses the operation that must finish before decoding resumes.
pub(super) enum PlaybackPhase {
    /// The delay gates the next instruction.
    Running,
    /// A decoded pulse waits for a screen-local input opportunity.
    Pending(
        /// Semantic button retained until delivery.
        InputButton,
    ),
    /// Physical acknowledgement owns the positioned caption.
    Caption(
        /// Caption text and presentation clock.
        Caption,
    ),
    /// The closed caption still consumes an eligible interpreter poll.
    CaptionReleased,
    /// Injection stops while ordinary menu closure finishes.
    Ended,
}

/// Owns decoded caption text and its independent presentation clock.
pub(super) struct Caption {
    /// Creation tick identifies the caption independently of its closing phase.
    pub(super) created: u64,
    /// File-owned characters drawn immediately once the window opens.
    pub(super) text: Vec<Character>,
    /// Presentation phase and its real-time origin, in 60 Hz ticks.
    pub(super) phase: CaptionPhase,
}

/// Owns caption opening, acknowledgement dwell, and closing timing.
pub(super) enum CaptionPhase {
    /// The caption's creation tick governs opening and acknowledgement dwell.
    Open,
    /// A physical press begins the two-tick closing animation.
    Closing {
        /// Real presentation tick when acknowledgement occurred.
        started: u64,
    },
}
