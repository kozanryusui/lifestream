//! Spins and stops the Battle Square handicap reels of window 28.
//!
//! Each drawn handicap owns a [`ReelColumn`] with three candidate choices. The
//! column of the current draw spins; columns of earlier draws stay on their
//! landed choice. [`ReelCadence`](crate::menu::cadence::ReelCadence) counts the
//! menu updates of the spinning phase.
//!
//! # Counters
//!
//! A spinning column advances its counter once per menu update. A stopped
//! column advances until its counter is a multiple of eight, which settles a
//! candidate on the result row. Row `r` of four shows candidate
//! `abs((r - 1 - trunc(counter / 8)) % 3)`. The landed candidate is the one on
//! row 2, `abs((1 - trunc(counter / 8)) % 3)`. Truncation and the remainder
//! round toward zero, as signed integer division does.
//!
//! [`ReelCadence::drawn`](crate::menu::cadence::ReelCadence::drawn) returns the
//! drawn values.

use lifestream_formats::HandicapChoice;

/// Holds a handicap reel column and its three candidate choices.
#[derive(Clone, Debug)]
pub(crate) struct ReelColumn {
    /// Choices of candidates 0 through 2 for the column's round.
    pub candidates: [HandicapChoice; 3],
    /// Signed menu-update counter; eight counts move the column by a candidate.
    pub counter: i16,
    /// Whether confirmation stopped the column.
    pub stopped: bool,
}

impl ReelColumn {
    /// Advances the counter by a menu update while the column spins or settles.
    pub(crate) fn advance(&mut self) {
        if !self.stopped || self.counter & 7 != 0 {
            self.counter = self.counter.wrapping_add(1);
        }
    }

    /// Returns the choice that row `row` of four shows for `counter`.
    pub(crate) fn row(&self, row: i32, counter: i16) -> &HandicapChoice {
        // Rust integer division and remainder round toward zero, as the original does.
        // The absolute remainder is below 3, so the index is always valid.
        let index = ((row - 1 - i32::from(counter) / 8) % 3).unsigned_abs() as usize;
        &self.candidates[index]
    }

    /// Returns the landed choice that the result text and handicap application use.
    pub(crate) fn landed(&self) -> &HandicapChoice {
        self.row(2, self.counter)
    }
}
