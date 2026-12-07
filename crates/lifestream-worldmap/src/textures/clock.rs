//! Selects animation frames from elapsed active time.
//!
//! The scene advances this clock once per presentation frame. Simulation ticks
//! never advance it; pause preserves the fractional callback interval.

use std::{num::NonZeroU8, time::Duration};

/// Terrain texture callback interval of 17 milliseconds in active scene time.
const CALLBACK_PERIOD: Duration = Duration::from_millis(17);

/// Measures active scene time independently of simulation and rendering cadence.
pub(crate) struct TextureClock {
    /// Active duration since scene activation; saturates instead of overflowing.
    elapsed: Duration,
    /// Scene-owned pause latch, authoritative until the owner changes it.
    pub paused: bool,
}

impl TextureClock {
    /// Starts a scene clock at the terrain texture callback cadence.
    pub fn new() -> Self {
        Self {
            elapsed: Duration::ZERO,
            paused: false,
        }
    }

    /// Adds active presentation time once per engine frame, ignoring paused time.
    pub fn advance(&mut self, elapsed: Duration) {
        if !self.paused {
            self.elapsed = self.elapsed.saturating_add(elapsed);
        }
    }

    /// Selects a frame from a sequence containing an initial frame and later frames.
    pub fn frame(&self, divisor: &NonZeroU8, following: usize) -> usize {
        let callbacks = self.elapsed.as_nanos() / CALLBACK_PERIOD.as_nanos();
        let frame = callbacks / u128::from(divisor.get());
        (frame % (following as u128 + 1)) as usize
    }
}
