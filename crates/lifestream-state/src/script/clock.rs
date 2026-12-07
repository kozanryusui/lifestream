//! Game clock operations live here.
//!
//! [`FF7Memory`] owns persistent whole-second counters and the fractional
//! accumulators required by the savemap binary representation.

use crate::FF7Memory;

impl FF7Memory {
    /// Resets the persistent play-time and countdown clocks.
    pub fn reset_game_clocks(&mut self) {
        self.savemap.total_seconds_played = 0;
        self.savemap.countdown_seconds = 0;
        self.savemap.play_time_fraction_accumulator = 0;
        self.savemap.countdown_time_fraction_accumulator = 0;
    }

    /// Advances the play-time clock by `units` of `1/0x10000` second.
    ///
    /// A carry beyond the low 16 bits of the fraction advances the whole seconds.
    /// The stock `0xFFFFFFFF` values therefore carry to zero seconds on the first advance.
    pub fn advance_play_time(&mut self, units: u32) {
        let total =
            u64::from(self.savemap.play_time_fraction_accumulator & 0xFFFF) + u64::from(units);
        self.savemap.total_seconds_played = self
            .savemap
            .total_seconds_played
            .wrapping_add((total >> 16) as u32);
        self.savemap.play_time_fraction_accumulator = (total & 0xFFFF) as u32;
    }

    /// Returns whether the current play-time second is in its first half.
    ///
    /// The party menu lights its hours colon during this half.
    pub fn play_time_in_first_half(&self) -> bool {
        self.savemap.play_time_fraction_accumulator & 0xFFFF < 0x8000
    }
}
