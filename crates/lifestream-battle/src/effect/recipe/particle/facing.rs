//! Defines particle sprite orientation from birth displacement.
//!
//! Effect definitions supply an origin, axis mask and tilt interval. Birth
//! sampling captures a world-space up vector. Sprite presentation rebuilds
//! its basis against the rendered camera without changing particle motion.

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Tilts a sprite's up vector around an axis derived from its birth position.
#[derive(Clone, Debug)]
pub struct ParticleFacing {
    /// Definition-owned origin in anchor-local Bevy world units, subtracted from birth displacement.
    pub origin: Vec3,
    /// Definition-owned finite XYZ multipliers applied to displacement before axis normalization.
    pub axes: Vec3,
    /// Definition-owned lower and upper tilt angles in radians around the sampled axis.
    pub tilt: Vec2,
}

impl ParticleFacing {
    /// Checks finite orientation inputs before the operation starts.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        ensure!(
            self.origin.is_finite()
                && self.axes.is_finite()
                && self.axes.abs().max_element() > 0.0
                && self.tilt.is_finite()
                && self.tilt.x <= self.tilt.y,
            "particle facing parameters are invalid"
        );
        Ok(())
    }
}
