//! Builds the stage fade levels of the original's rise, hold and fall tasks.
//!
//! Effects darken or tint the stage with a Q12 fade level that a task raises
//! by a fixed step per battle frame, holds, and lowers by a fixed step. The
//! level maps to an [`ArenaFadeRecipe`](super::ArenaFadeRecipe) weight
//! through [`color::stage_weight`].
//!
//! [`StageRamp`] keeps the steps in Q16 units (`0x10000` per Q12 unit), so
//! both forms of the original compute exactly:
//!
//! | Form | Rise | Fall |
//! | --- | --- | --- |
//! | Q16 accumulator ([`StageRamp::q16`]) | step `(peak << 16) / rise` | step `(top << 16) / fall`, `top` from [`RampTop`] |
//! | Q12 step ([`StageRamp`] fields) | step `s << 16` | step `f << 16` from an explicit level |
//!
//! The level at an age is `0` before `delay`, `(k * rise_step) >> 16` for
//! `k = age - delay` below `rise_frames`, `hold` until `fall_age`, and
//! `(fall_from - (age - fall_age) * fall_step) >> 16` from `fall_age`.
//! Levels below zero give weight `0.0`.

use crate::color;

/// Selects the level that a Q16 accumulator fall starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RampTop {
    /// Falls from the requested peak, `peak << 16`.
    Peak,
    /// Falls from the level that the rise reached, `(rise * step) >> 16`.
    Reached,
}

/// Describes a stage fade level that rises, holds and falls.
///
/// Levels are Q12 (`0x1000` is the full color). Steps and the fall start are
/// Q16. Ages count battle frames from the fade's first sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageRamp {
    /// Battle frames at level zero before the rise.
    pub delay: u32,
    /// Rise step per battle frame in Q16 units.
    pub rise_step: i64,
    /// Battle frames of the rise.
    pub rise_frames: u32,
    /// Q12 level from the end of the rise until the fall.
    pub hold: i64,
    /// Age of the first falling sample.
    pub fall_age: u32,
    /// Q16 level that the fall starts from.
    pub fall_from: i64,
    /// Fall step per battle frame in Q16 units.
    pub fall_step: i64,
}

impl StageRamp {
    /// Builds the ramp of a Q16 accumulator task.
    ///
    /// The rise steps by `(peak << 16) / rise` for `rise` frames from age 0 and
    /// holds the level it reached. From `fall_age` the level falls from `top`
    /// to zero in `fall` frames, stepping by `(top << 16) / fall`. `rise` and
    /// `fall` must be positive.
    pub const fn q16(peak: i64, rise: u32, fall_age: u32, fall: u32, top: RampTop) -> StageRamp {
        let rise_step = (peak << 16) / rise as i64;
        let hold = (rise as i64 * rise_step) >> 16;
        let fall_from = match top {
            RampTop::Peak => peak << 16,
            RampTop::Reached => hold << 16,
        };
        StageRamp {
            delay: 0,
            rise_step,
            rise_frames: rise,
            hold,
            fall_age,
            fall_from,
            fall_step: fall_from / fall as i64,
        }
    }

    /// Returns the Q12 level at an age.
    pub const fn level(&self, age: u32) -> i64 {
        if age >= self.fall_age {
            (self.fall_from - (age - self.fall_age) as i64 * self.fall_step) >> 16
        } else if age < self.delay {
            0
        } else if age - self.delay < self.rise_frames {
            ((age - self.delay) as i64 * self.rise_step) >> 16
        } else {
            self.hold
        }
    }

    /// Returns the arena fade weight at an age.
    pub const fn weight(&self, age: u32) -> f32 {
        // Clamping keeps the cast lossless; every level outside 0..=0x1000 maps
        // to the same weight as the bound.
        let level = self.level(age);
        let level = if level < 0 {
            0
        } else if level > 0x1000 {
            0x1000
        } else {
            level
        };
        color::stage_weight(level as i32)
    }

    /// Returns the weights of ages `0..frames`.
    pub fn weights(&self, frames: u32) -> Vec<f32> {
        (0..frames).map(|age| self.weight(age)).collect()
    }
}
