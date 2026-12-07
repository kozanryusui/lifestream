//! Owns logical clip selection and a render-independent animation phase.
//!
//! Fixed simulation advances the phase. Presentation seeks Bevy's player on
//! every render frame, including interpolation between authored source poses.

use super::ModelAssets;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Selects locomotion-driven or explicitly requested animation.
#[derive(Debug, Clone, Default)]
pub(crate) enum AnimationSelection {
    /// Chooses idle or running from accepted horizontal displacement.
    #[default]
    Automatic,
    /// Selects a catalog clip, clamped to the final available clip.
    Forced(
        /// Requested zero-based catalog clip index.
        usize,
    ),
}

/// Controls playback at the final authored pose.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum AnimationEnd {
    /// Interpolates the final pose back to the first pose.
    #[default]
    Loop,
    /// Holds the final authored pose after completion.
    Hold,
}

/// Retains animation intent and fixed phase independently of visibility.
#[derive(Debug, Clone)]
pub(crate) struct ModelAnimation {
    /// Simulation-owned clip request, authoritative until replaced.
    pub selection: AnimationSelection,
    /// Simulation-owned endpoint policy.
    pub end: AnimationEnd,
    /// Tick units per source pose; zero pauses, leaders initialize to two.
    pub divisor: u8,
    /// Selected catalog clip after fixed arbitration.
    pub clip: usize,
    /// Current source-pose phase, including fractional tick remainder.
    pub phase: f64,
    /// Source-pose phase before the latest advance, used for render interpolation and frame-selected particles.
    pub previous: f64,
    /// Exact tick-unit remainder for fractional source-pose rates.
    remainder: u8,
}

impl Default for ModelAnimation {
    /// Starts automatic looping playback at the leader's normal rate.
    fn default() -> Self {
        Self {
            selection: AnimationSelection::Automatic,
            end: AnimationEnd::Loop,
            divisor: 2,
            clip: 0,
            phase: 0.0,
            previous: 0.0,
            remainder: 0,
        }
    }
}

impl ModelAnimation {
    /// Discards interpolation when a caller resets the source-pose phase.
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.previous = 0.0;
        self.remainder = 0;
    }

    /// Seeks a source pose and discards previous interpolation.
    /// Fractional poses round down to the representable tick remainder on advancement.
    pub(crate) fn seek(&mut self, phase: f64) -> Result<()> {
        ensure!(phase.is_finite() && phase >= 0.0, "invalid animation phase");
        self.phase = phase;
        self.previous = phase;
        self.remainder = (phase.fract() * f64::from(self.divisor)).floor() as u8;
        Ok(())
    }

    /// Takes the pose of the chocobo that carries this rider.
    ///
    /// The rider shows clip 2 while the chocobo shows clip 0 and clip 3
    /// otherwise, at the frame of the chocobo, so the two stay in step. The
    /// rider clips 2 and 3 have the frame counts of the chocobo clips 0 and 1.
    /// Call it after both actors advanced in the tick.
    pub(crate) fn follow(&mut self, carrier: &ModelAnimation) {
        self.clip = 2 + usize::from(carrier.clip != 0);
        self.phase = carrier.phase;
        self.previous = carrier.previous;
        self.remainder = carrier.remainder;
    }

    /// Advances after accepted movement once per 30 Hz simulation tick.
    ///
    /// Automatic selection picks clip 0 when idle and 1 when moving; a rider
    /// attached to a chocobo picks clips 2 and 3 instead, from the carrier's movement.
    /// A rider always selects automatically and loops: the mount script forces
    /// clip 2 before mounting, and the ride ignores that choice, so the rider
    /// runs while the chocobo runs.
    pub fn advance(&mut self, moved_squared: f32, rider: bool, frames: &[usize]) {
        if rider {
            self.selection = AnimationSelection::Automatic;
            self.end = AnimationEnd::Loop;
        }
        let requested = match self.selection {
            AnimationSelection::Automatic => {
                usize::from(moved_squared > 99.0) + if rider { 2 } else { 0 }
            }
            AnimationSelection::Forced(index) => index,
        };
        self.clip = requested.min(frames.len().saturating_sub(1));
        let Some(&count) = frames.get(self.clip).filter(|count| **count > 0) else {
            return;
        };
        let limit = count as f64;
        self.phase = match self.end {
            AnimationEnd::Loop => self.phase.rem_euclid(limit),
            AnimationEnd::Hold => self.phase.min(limit - 1.0),
        };
        self.previous = self.phase;
        if self.divisor != 0 {
            let units = u16::from(self.remainder) + 2;
            let divisor = u16::from(self.divisor);
            self.remainder = (units % divisor) as u8;
            self.phase = self.phase.floor()
                + f64::from(units / divisor)
                + f64::from(self.remainder) / f64::from(self.divisor);
            if matches!(self.end, AnimationEnd::Hold) {
                self.phase = self.phase.min(limit - 1.0);
                if self.phase == limit - 1.0 {
                    self.remainder = 0;
                }
            }
        }
    }

    /// Samples a pose before Bevy evaluates targets, without advancing its clock.
    pub fn sample(&self, fraction: f32, assets: &ModelAssets, player: &mut AnimationPlayer) {
        let (Some(node), Some(&count)) =
            (assets.nodes.get(self.clip), assets.frames.get(self.clip))
        else {
            return;
        };
        if count == 0 {
            return;
        }
        let phase =
            self.previous + (self.phase - self.previous) * f64::from(fraction.clamp(0.0, 1.0));
        let phase = match self.end {
            AnimationEnd::Loop => phase.rem_euclid(count as f64),
            AnimationEnd::Hold => phase.min(count.saturating_sub(1) as f64),
        };
        player.stop_all();
        player
            .play(*node)
            .pause()
            .set_seek_time(phase as f32 / 30.0);
    }
}
