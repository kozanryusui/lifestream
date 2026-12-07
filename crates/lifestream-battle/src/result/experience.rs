//! Advances result EXP counters from committed character growth.
//!
//! Party actors own fixed samples. The result controller drives two display
//! steps per 30 Hz tick; presentation interpolates these samples independently
//! of the saved EXP already committed during ending.

use lifestream_state::character_state::growth::ExperienceInterval;

use bevy::prelude::*;
use lifestream_formats::kernel::kernel1::init::CharacterRecord;

/// Supplies sampled EXP fields for a result row.
pub(crate) struct ExperienceDisplay {
    /// Cumulative EXP points rounded down from the interpolated sample.
    pub points: u32,
    /// EXP points remaining to the displayed level's threshold.
    pub next: u32,
    /// Character level selected by the retained growth intervals, in1..=99.
    pub level: u8,
    /// Gauge width in logical UI pixels, bounded to0..=61.
    pub progress: f32,
}

/// Retains displayed EXP samples on an eligible party actor through result teardown.
#[derive(Component, Debug)]
pub(crate) struct ExperienceCounter {
    /// Result-controller sample before the latest 30 Hz tick, in EXP points times 256.
    pub previous: u64,
    /// Result-controller sample after the latest tick, in EXP points times 256.
    pub current: u64,
    /// Committed destination in EXP points; stays authoritative for this result.
    pub target: u32,
}

impl ExperienceCounter {
    /// Projects fixed samples at a render fraction bounded to0..=1.
    ///
    /// Retained intervals supply intermediate levels. The committed record
    /// supplies final values when the counter reaches its destination.
    pub(crate) fn display(
        &self,
        intervals: &[ExperienceInterval],
        record: &CharacterRecord,
        fraction: f64,
    ) -> ExperienceDisplay {
        let shown = (self.previous as f64
            + (self.current as f64 - self.previous as f64) * fraction.clamp(0.0, 1.0))
            / 256.0;
        let points = shown.clamp(0.0, f64::from(self.target)) as u32;
        let mut display = ExperienceDisplay {
            points,
            next: record.exp_to_next,
            level: record.level,
            progress: f32::from(record.level_progress_bar.min(61)),
        };
        if shown < f64::from(self.target) {
            if let Some(interval) = intervals
                .iter()
                .find(|interval| shown < f64::from(interval.end))
            {
                display.level = interval.level;
                display.next = interval.end.saturating_sub(points);
                let width = interval.end.saturating_sub(interval.start);
                // The width rounds down like the saved gauge byte, so the bar
                // ends on the committed record's width without shrinking.
                display.progress = if width == 0 {
                    0.0
                } else {
                    (u64::from(points.saturating_sub(interval.start)) * 61 / u64::from(width))
                        .min(61) as f32
                };
            }
        }
        display
    }

    /// Seeds fixed display samples from the EXP before the committed award.
    pub(super) fn new(previous: u32, target: u32) -> Self {
        Self {
            previous: u64::from(previous) * 256,
            current: u64::from(previous) * 256,
            target,
        }
    }

    /// Advances two 60 Hz display steps within a 30 Hz result tick.
    ///
    /// Each step adds `interval_width / 256` EXP points. Threshold crossings
    /// discard fractional carry before proceeding into the next interval.
    pub(super) fn advance(&mut self, intervals: &[ExperienceInterval]) {
        self.previous = self.current;
        let target = u64::from(self.target) * 256;
        for _ in 0..2 {
            if self.current >= target {
                break;
            }
            let Some(interval) = intervals
                .iter()
                .find(|interval| self.current < u64::from(interval.end) * 256)
            else {
                self.current = target;
                break;
            };
            let width = u64::from(interval.end.saturating_sub(interval.start));
            if width == 0 {
                self.current = target;
                break;
            }
            self.current = (self.current + width)
                .min(u64::from(interval.end) * 256)
                .min(target);
        }
    }

    /// Completes the displayed award without changing persistent character EXP.
    pub(super) fn finish(&mut self) {
        self.current = u64::from(self.target) * 256;
        self.previous = self.current;
    }

    /// Reports whether display has reached the committed EXP destination.
    pub(crate) fn complete(&self) -> bool {
        self.current >= u64::from(self.target) * 256
    }
}
