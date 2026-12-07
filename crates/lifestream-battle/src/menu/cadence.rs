//! Paces the stop delay and the drawn counters of Tifa's Limit reels and the
//! Battle Square handicap reels.
//!
//! The owning reel state calls [`ReelCadence::advance`] once per menu update,
//! before it advances its counters. The HUD draws [`ReelCadence::shown`].
//!
//! # Drawn counters
//!
//! The battle frame runs four menu updates and draws only during the fourth,
//! before that update advances the counters. The screen therefore shows every
//! fourth counter value.

/// Defines the menu updates after the spin starts before a reel can stop.
const STOP_DELAY: u8 = 10;

/// Counts the stop delay and keeps the counters that the screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReelCadence {
    /// Menu updates left before confirmation can stop a reel.
    delay: u8,
    /// Menu updates run in the current battle frame, from zero through three.
    updates: u8,
    /// Counters drawn on screen in reel order, taken at the fourth menu update of
    /// each battle frame.
    pub shown: Vec<i16>,
}

impl ReelCadence {
    /// Starts the cadence with the initial stop delay and the drawn counters `shown`.
    pub(crate) fn new(shown: Vec<i16>) -> Self {
        Self {
            delay: STOP_DELAY,
            updates: 0,
            shown,
        }
    }

    /// Advances the stop delay by a menu update.
    ///
    /// The caller passes the counters before this update advances them; the
    /// fourth update of each battle frame records them as [`ReelCadence::shown`].
    pub(crate) fn advance(&mut self, counters: impl Iterator<Item = i16>) {
        if self.updates == 3 {
            self.shown = counters.collect();
        }
        self.updates = (self.updates + 1) & 3;
        self.delay = self.delay.saturating_sub(1);
    }

    /// Reports whether the stop delay has passed, so confirmation can stop a reel.
    pub(crate) fn ready(&self) -> bool {
        self.delay == 0
    }
}
