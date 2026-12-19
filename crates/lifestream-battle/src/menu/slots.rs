//! Spins and stops Cait Sith's Slots reels in the battle menu.
//!
//! Menu selection owns the [`SlotSpin`] while the Slots window is open. The fixed
//! menu tick advances the counters; confirmation stops the reels in order and
//! submits the stopped symbols. The HUD reads the counters to draw the reels.
//!
//! # Counters
//!
//! Each counter advances once per menu update while its reel spins. A symbol step
//! lasts 8 updates; row `r` of three shows sequence entry `(r - counter / 8) & 15`
//! and row 1 is the result row. A stopped reel keeps advancing until its counter is
//! a multiple of 8.
//!
//! # Assist
//!
//! The first stop decides from reel 0's symbol and the play-time seconds whether
//! the stop assists the player. An assisted stop lets reels 1 and 2 move up to four
//! more steps each until they match the reel before them. Without assist, reel 2
//! moves on while all three symbols match.
//!
//! # Drawing
//!
//! [`ReelCadence`] keeps the stop delay and the drawn counters. The original
//! draws the counters once per battle frame; Lifestream draws the fractional
//! counter of [`ReelCadence::drawn`] on every render.

use crate::menu::cadence::ReelCadence;

/// Lists the symbol sequence of each reel; symbols run from 0 through 5.
const SEQUENCES: [[u8; 16]; 3] = [
    [2, 5, 4, 3, 1, 2, 4, 0, 1, 3, 5, 2, 4, 0, 5, 1],
    [1, 2, 4, 0, 2, 1, 3, 5, 4, 0, 2, 1, 5, 4, 2, 3],
    [2, 4, 3, 2, 1, 4, 0, 5, 2, 1, 3, 2, 4, 1, 2, 5],
];

/// Defines the menu updates per symbol step.
const STEP: i16 = 8;

/// Defines the extra steps an assisted reel may move after stopping.
const CORRECTIONS: u8 = 4;

/// Tracks the Slots counters, stops and assist while the Slots window is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotSpin {
    /// Per-reel counters in menu updates.
    pub counters: [i16; 3],
    /// Number of stopped reels; reels stop in order.
    pub stopped: usize,
    /// Stop delay and the counters at the start of the fixed tick.
    cadence: ReelCadence,
    /// Result symbols at the end of the previous update.
    results: [u8; 3],
    /// Whether the first stop assists the later reels.
    assist: bool,
    /// Extra steps left for reels 1 and 2 under assist.
    corrections: [u8; 2],
}

impl SlotSpin {
    /// Opens three spinning reels with the initial stop delay.
    pub(crate) fn new() -> Self {
        Self {
            counters: [0; 3],
            stopped: 0,
            cadence: ReelCadence::new(vec![0; 3]),
            results: [0; 3],
            assist: false,
            corrections: [0; 2],
        }
    }

    /// Advances the counters and the stop delay by a menu update.
    pub(crate) fn advance(&mut self) {
        self.results = self.symbols();
        let [first, second, third] = self.results;
        for reel in 0..3 {
            let Some(counter) = self.counters.get(reel).cloned() else {
                continue;
            };
            let step = if reel >= self.stopped || counter & (STEP - 1) != 0 {
                true
            } else if reel == 1 {
                self.assist && first != second && self.correct(0)
            } else if reel == 2 && self.assist {
                second != third && self.correct(1)
            } else {
                reel == 2 && first == second && second == third
            };
            if step {
                if let Some(counter) = self.counters.get_mut(reel) {
                    *counter = counter.wrapping_add(1);
                }
            }
        }
        self.cadence.advance();
    }

    /// Records the counters at the start of a fixed tick for drawing.
    pub(crate) fn mark(&mut self) {
        self.cadence.mark(self.counters.iter().copied());
    }

    /// Returns a reel's drawn counter `fraction` of the way through the fixed tick.
    pub(crate) fn drawn(&self, reel: usize, fraction: f32) -> f32 {
        let current = self.counters.get(reel).copied().unwrap_or(0);
        self.cadence.drawn(reel, current, fraction)
    }

    /// Spends an assist step of reel `index + 1` and reports whether one was left.
    fn correct(&mut self, index: usize) -> bool {
        match self.corrections.get_mut(index) {
            Some(left) if *left > 0 => {
                *left -= 1;
                true
            }
            _ => false,
        }
    }

    /// Stops the next spinning reel once the delay has passed.
    ///
    /// `seconds` is the play time in whole seconds; the first stop reads it to
    /// decide the assist: reel 0 symbol 0 assists when `seconds & 0x3f == 0`,
    /// symbols 1 and 5 when `seconds & 1 == 0`, symbols 2 and 4 always and symbol 3
    /// when `seconds & 3 == 0`.
    pub(crate) fn stop(&mut self, seconds: u32) {
        if !self.cadence.ready() || self.stopped >= 3 {
            return;
        }
        match self.stopped {
            0 => {
                self.assist = match self.results.first() {
                    Some(0) => seconds & 0x3f == 0,
                    Some(1 | 5) => seconds & 1 == 0,
                    Some(2 | 4) => true,
                    Some(3) => seconds & 3 == 0,
                    _ => false,
                }
            }
            reel if self.assist => {
                if let Some(left) = self.corrections.get_mut(reel - 1) {
                    *left = CORRECTIONS;
                }
            }
            _ => {}
        }
        self.stopped += 1;
    }

    /// Reports whether every reel has stopped.
    pub(crate) fn finished(&self) -> bool {
        self.stopped == 3
    }

    /// Returns the symbols on the result row of the three reels.
    pub(crate) fn symbols(&self) -> [u8; 3] {
        [0, 1, 2].map(|reel| {
            let counter = self.counters.get(reel).cloned().unwrap_or(0);
            // A reel between steps reports the symbol entering the result row.
            let between = i32::from(counter & (STEP - 1) != 0);
            symbol(reel, counter, 1 + between)
        })
    }
}

/// Returns the symbol on `row` of reel `reel` at `counter`.
pub(crate) fn symbol(reel: usize, counter: i16, row: i32) -> u8 {
    let index = (row - (i32::from(counter) >> 3)) & 15;
    SEQUENCES
        .get(reel)
        .and_then(|sequence| {
            usize::try_from(index)
                .ok()
                .and_then(|index| sequence.get(index))
        })
        .cloned()
        .unwrap_or(0)
}
