//! Defines sprite display colors and finite fade intervals.
//!
//! Definitions supply normalized display RGB and opacity; behaviors can build
//! a per-birth color track when each sprite has its own sequence. Operation start
//! checks endpoints and display duration. Presentation interpolates fixed color
//! samples through each sprite birth's material instances.

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Defines display RGB and opacity over a sprite's fixed age.
#[derive(Clone, Debug)]
pub enum SpriteColor {
    /// Holds a display color throughout the sprite's lifetime.
    Fixed {
        /// Definition-owned normalized display RGB and opacity, with channels in `0..=1`.
        color: Vec4,
    },
    /// Interpolates colors between fixed ages and holds the endpoints outside that interval.
    Fade {
        /// Definition-owned normalized display RGB and opacity before fading.
        from: Vec4,
        /// Definition-owned normalized display RGB and opacity after fading.
        to: Vec4,
        /// Definition-owned first fade age in battle frames.
        start: u16,
        /// Definition-owned final fade age in battle frames, greater than `start` and below the display duration.
        end: u16,
    },
    /// Displays a color for each battle frame and holds the last color afterward.
    Steps(
        /// Definition-owned normalized display RGB and opacity in age order, with 1..=4096 entries.
        &'static [Vec4],
    ),
    /// Displays a behavior-computed color for each battle frame and holds the last color afterward.
    ///
    /// Behaviors build it at birth when each sprite has its own color sequence.
    Track(
        /// Behavior-owned normalized display RGB and opacity in age order, with 1..=4096 entries.
        Arc<[Vec4]>,
    ),
}

impl SpriteColor {
    /// Holds an opaque gray with normalized `level` in every RGB channel.
    pub const fn gray(level: f32) -> Self {
        Self::Fixed {
            color: Vec4::new(level, level, level, 1.0),
        }
    }

    /// Checks normalized colors, step counts and the fade interval before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        let colors: Vec<&Vec4> = match self {
            Self::Fixed { color } => vec![color],
            Self::Fade {
                from,
                to,
                start,
                end,
            } => {
                ensure!(
                    start < end && *end < 4096,
                    "effect sprite fade interval is invalid"
                );
                vec![from, to]
            }
            Self::Steps(colors) => colors.iter().collect(),
            Self::Track(colors) => colors.iter().collect(),
        };
        ensure!(
            (1..=4096).contains(&colors.len()),
            "effect sprite color steps require 1..=4096 entries"
        );
        ensure!(
            colors.iter().all(|color| color.is_finite()
                && color.cmpge(Vec4::ZERO).all()
                && color.cmple(Vec4::ONE).all()),
            "effect sprite color is outside normalized channel bounds"
        );
        Ok(())
    }

    /// Samples the checked color at a sprite age measured in battle frames.
    pub(crate) fn sample(&self, age: usize) -> Vec4 {
        match self {
            Self::Fixed { color } => *color,
            Self::Fade {
                from,
                to,
                start,
                end,
            } => {
                let duration = end.saturating_sub(*start).max(1);
                let amount =
                    (age.saturating_sub(usize::from(*start)) as f32 / f32::from(duration)).min(1.0);
                from.lerp(*to, amount)
            }
            Self::Steps(colors) => colors
                .get(age)
                .or(colors.last())
                .cloned()
                .unwrap_or(Vec4::ONE),
            Self::Track(colors) => colors
                .get(age)
                .or(colors.last())
                .cloned()
                .unwrap_or(Vec4::ONE),
        }
    }
}
