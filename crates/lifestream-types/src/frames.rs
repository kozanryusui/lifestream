//! Durations counted in frames of the 30 Hz game tick.

use log::warn;
use std::time::Duration;

/// Game tick rate in frames per second.
const FRAMES_PER_SECOND: f32 = 30.0;

/// Length of a 30 Hz game tick: `1 / 30` s rounded down to whole nanoseconds.
///
/// The fixed clock steps by exactly this value, so a duration of `n` frames
/// equals the time of `n` fixed ticks.
pub const FRAME: Duration = Duration::from_nanos(33_333_333);

/// Stores a script duration in 30 Hz frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDuration(pub u16);

impl FrameDuration {
    /// Converts the duration to the time of the same number of [`FRAME`] ticks.
    pub fn as_duration(&self) -> Duration {
        FRAME.saturating_mul(u32::from(self.0))
    }

    /// Converts the duration to a frame count at `fps`, rounding up.
    ///
    /// Returns at least `1`. Returns `1` when `fps` is not a positive finite
    /// value.
    pub fn as_frames(&self, fps: f32) -> u32 {
        if !fps.is_finite() || fps <= 0.0 {
            warn!("FrameDuration::as_frames received invalid fps={fps}; returning 1");
            return 1;
        }

        let scaled = (f64::from(self.0) * f64::from(fps) / f64::from(FRAMES_PER_SECOND)).ceil();

        if !scaled.is_finite() {
            warn!("FrameDuration::as_frames produced a non-finite result; returning u32::MAX");
            return u32::MAX;
        }

        if scaled <= 1.0 {
            return 1;
        }

        if scaled >= f64::from(u32::MAX) {
            return u32::MAX;
        }

        scaled as u32
    }
}
