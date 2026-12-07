//! Defines finite sprite display schedules over bound source frames.
//!
//! Recipes select bank playback, a birth-selected held frame or a finite cycle.
//! Operation start checks duration and choice limits. Binding checks source
//! indices; birth preparation selects the display sequence for its controller.

use super::SpriteChoice;

/// Selects source-frame progression and sprite lifetime on the 15 Hz clock.
#[derive(Clone, Debug)]
pub enum SpritePlayback {
    /// Displays the bank's frames once in their declared order.
    Bank,
    /// Displays a birth-selected source frame throughout a finite lifetime.
    Hold {
        /// Definition-owned zero-based source-frame choice, resolved at birth.
        frame: SpriteChoice<usize>,
        /// Definition-owned display duration in battle frames, in 1..=4096.
        ticks: u16,
    },
    /// Repeats the bank's frame order throughout a finite lifetime.
    Cycle {
        /// Definition-owned display duration in battle frames, in 1..=4096.
        ticks: u16,
    },
}
