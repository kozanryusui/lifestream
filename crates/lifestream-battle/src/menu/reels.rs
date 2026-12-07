//! Spins and stops Tifa's Limit reels in the battle menu.
//!
//! Menu selection owns the [`ReelSpin`] while the reel window is open. The fixed
//! menu tick advances the counters; confirmation stops the reels in order and
//! submits the stopped symbols. The HUD reads the counters to draw the reels.
//!
//! # Counters
//!
//! Each reel counter advances once per menu update while the reel spins. A
//! stopped reel keeps advancing until its counter is a multiple of four, which
//! settles a symbol on the result row. Row `r` of five shows sequence entry
//! `(r - counter / 4) & 15`, with the division truncated toward zero; row 2 is
//! the result row.
//!
//! [`ReelCadence`] keeps the drawn counters, which the screen shows at every
//! fourth value. Symbols step every four counts while the scroll offset cycles
//! every eight, so drawing the values in between would change a visible row's
//! symbol in place.

use crate::{menu::cadence::ReelCadence, turn::command::ReelSymbol};

/// Lists the symbol sequence of each reel candidate cell `3 * level + position`.
///
/// Values: 0 Miss, 1 Hit, 2 Yeah!. Cells 2, 5 and 8 have no assigned attack.
const SEQUENCES: [[u8; 16]; 10] = [
    [1, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 0, 2, 2, 2, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0; 16],
    [1, 1, 0, 2, 2, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 0, 2, 2, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1],
    [0; 16],
    [1, 1, 1, 0, 0, 2, 0, 2, 0, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 0, 0, 2, 0, 2, 0, 0, 1, 1, 1, 1, 1],
    [0; 16],
    [1, 1, 1, 1, 0, 0, 0, 2, 0, 0, 0, 0, 1, 1, 1, 1],
];

/// Defines the row whose symbol a stopped reel reports.
const RESULT_ROW: i32 = 2;

/// Tracks the reel counters and stops while Tifa's reel window is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReelSpin {
    /// Per-reel counters in menu updates, in reel order.
    pub counters: Vec<i16>,
    /// Number of stopped reels; reels stop in order, so reel `n` is stopped when `n < stopped`.
    pub stopped: usize,
    /// Stop delay and the counters drawn on screen.
    pub cadence: ReelCadence,
}

impl ReelSpin {
    /// Opens `count` spinning reels with the initial stop delay.
    pub(crate) fn new(count: usize) -> Self {
        Self {
            counters: vec![0; count],
            stopped: 0,
            cadence: ReelCadence::new(vec![0; count]),
        }
    }

    /// Advances the counters and the stop delay by a menu update.
    ///
    /// The fourth update of each battle frame first records the counters it draws.
    pub(crate) fn advance(&mut self) {
        self.cadence.advance(self.counters.iter().copied());
        for (reel, counter) in self.counters.iter_mut().enumerate() {
            if reel >= self.stopped || *counter & 3 != 0 {
                *counter = counter.wrapping_add(1);
            }
        }
    }

    /// Stops the next spinning reel once the delay has passed.
    pub(crate) fn stop(&mut self) {
        if self.cadence.ready() && self.stopped < self.counters.len() {
            self.stopped += 1;
        }
    }

    /// Reports whether every reel has stopped.
    pub(crate) fn finished(&self) -> bool {
        self.stopped == self.counters.len()
    }

    /// Returns the result symbols of the reels in order.
    ///
    /// `candidates` pairs each reel with its sequence cell.
    pub(crate) fn symbols(&self, candidates: &[usize]) -> Vec<ReelSymbol> {
        self.counters
            .iter()
            .zip(candidates)
            .map(|(counter, candidate)| symbol(*candidate, *counter, RESULT_ROW))
            .collect()
    }

    /// Returns a reel's drawn downward scroll within its symbol step, in logical pixels.
    ///
    /// Native offsets are `(counter & 7) * 4` while spinning and `(counter & 3) * 8`
    /// while settling, in native pixels; logical pixels halve them. The offset uses
    /// the [`ReelCadence::shown`] counter.
    pub(crate) fn scroll(&self, reel: usize) -> f32 {
        let Some(counter) = self.cadence.shown.get(reel) else {
            return 0.0;
        };
        if reel < self.stopped {
            f32::from(*counter & 3) * 4.0
        } else {
            f32::from(*counter & 7) * 2.0
        }
    }
}

/// Returns the symbol on `row` of a reel with sequence cell `candidate` and `counter`.
///
/// Unknown cells show Miss.
pub(crate) fn symbol(candidate: usize, counter: i16, row: i32) -> ReelSymbol {
    let index = (row - i32::from(counter) / 4) & 15;
    let value = SEQUENCES.get(candidate).and_then(|sequence| {
        usize::try_from(index)
            .ok()
            .and_then(|index| sequence.get(index))
    });
    match value {
        Some(1) => ReelSymbol::Hit,
        Some(2) => ReelSymbol::Yeah,
        _ => ReelSymbol::Miss,
    }
}
