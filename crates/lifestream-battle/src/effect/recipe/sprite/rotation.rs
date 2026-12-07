//! Defines sprite birth angles and quad-local angular motion.
//!
//! Definitions supply angle choices and angular rates. Invocation-owned visual
//! randomness selects birth phases. Presentation adds rotation using the sprite's
//! fixed display clock and interpolates between its sampled ages.

use anyhow::{ensure, Result};
use rand::{rngs::SmallRng, RngExt};
use std::f32::consts::TAU;

/// Selects a quad-local Z angle at birth.
#[derive(Clone, Copy, Debug)]
pub enum SpriteAngle {
    /// Uses a definition-supplied angle.
    Fixed {
        /// Definition-owned finite angle in radians around quad-local Z.
        angle: f32,
    },
    /// Samples an angle uniformly over a turn using invocation-owned visual randomness.
    Random,
}

/// Defines birth phase and rotation speed around quad-local Z.
///
/// Camera-facing quads turn in the camera plane.
#[derive(Clone, Debug)]
pub struct SpriteRotation {
    /// Definition-owned birth phase sampled independently for each sprite.
    pub phase: SpriteAngle,
    /// Definition-owned finite angular rate in radians per second.
    pub speed: f32,
}

impl SpriteRotation {
    /// Supplies zero phase and zero angular rate.
    pub const DEFAULT: Self = Self {
        phase: SpriteAngle::Fixed { angle: 0.0 },
        speed: 0.0,
    };
}

impl SpriteAngle {
    /// Checks fixed angle inputs before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        if let Self::Fixed { angle } = self {
            ensure!(angle.is_finite(), "effect sprite angle is non-finite");
        }
        Ok(())
    }

    /// Samples the birth angle while preserving the random stream for fixed choices.
    pub(crate) fn sample(&self, random: &mut SmallRng) -> f32 {
        match self {
            Self::Fixed { angle } => *angle,
            Self::Random => random.random_range(0.0..TAU),
        }
    }
}
