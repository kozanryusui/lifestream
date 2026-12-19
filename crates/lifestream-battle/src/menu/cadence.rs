//! Paces the stop delay and the drawn counters of Tifa's Limit reels, Cait
//! Sith's Slots and the Battle Square handicap reels.
//!
//! The owning reel state calls [`ReelCadence::mark`] at the start of each fixed
//! tick and [`ReelCadence::advance`] once per menu update. The HUD draws
//! [`ReelCadence::drawn`].
//!
//! # Drawn counters
//!
//! The original draws the counters once per battle frame, at every fourth menu
//! update. Lifestream draws them on every render instead: each counter moves
//! from its value at the start of the latest fixed tick to its current value by
//! the fixed-time overstep. This changes only the drawing; the counters, the
//! stop delay and the stops keep the original menu-update timing.

/// Defines the menu updates after the spin starts before a reel can stop.
const STOP_DELAY: u8 = 10;

/// Counts the stop delay and keeps the counters from the start of the fixed tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReelCadence {
    /// Menu updates left before confirmation can stop a reel.
    delay: u8,
    /// Counters in reel order at the start of the latest fixed tick.
    previous: Vec<i16>,
}

impl ReelCadence {
    /// Starts the cadence with the initial stop delay and the current `counters`.
    pub(crate) fn new(counters: Vec<i16>) -> Self {
        Self {
            delay: STOP_DELAY,
            previous: counters,
        }
    }

    /// Records `counters` at the start of a fixed tick, before its menu updates.
    ///
    /// Call it also on ticks that hold the counters, so the drawn reels stay still.
    pub(crate) fn mark(&mut self, counters: impl Iterator<Item = i16>) {
        self.previous.clear();
        self.previous.extend(counters);
    }

    /// Advances the stop delay by a menu update.
    pub(crate) fn advance(&mut self) {
        self.delay = self.delay.saturating_sub(1);
    }

    /// Reports whether the stop delay has passed, so confirmation can stop a reel.
    pub(crate) fn ready(&self) -> bool {
        self.delay == 0
    }

    /// Returns the drawn counter of a reel whose current counter is `current`.
    ///
    /// The value is `fraction` of the way from the counter at the start of the
    /// fixed tick to `current`. A reel without a recorded counter draws `current`.
    pub(crate) fn drawn(&self, reel: usize, current: i16, fraction: f32) -> f32 {
        let Some(previous) = self.previous.get(reel) else {
            return f32::from(current);
        };
        let step = f32::from(current.wrapping_sub(*previous));
        f32::from(*previous) + step * fraction.clamp(0.0, 1.0)
    }
}
