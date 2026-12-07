//! Tracks a particle's fade after its upward-to-downward velocity turn.
//!
//! Particle motion updates this phase on the sequence's fixed clock and publishes
//! sprite color multipliers for interpolated rendering. The phase retires the
//! particle after fading; sprite playback also caps its total lifetime.

use crate::effect::sprite::SpriteModulation;

use bevy::prelude::*;

/// Retains the fade age after a particle stops ascending in Bevy world Y.
///
/// Particle birth starts without a fade age. Motion begins the fade on its first
/// nonascending update, then retires it after the finite phase duration. Pause
/// holds the phase with the sprite clock; removing the sequence cancels it.
#[derive(Component)]
pub(crate) struct ParticleApex {
    /// Definition-owned fade duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Motion-owned elapsed fade ticks; absence means no nonascending motion update has occurred.
    pub age: Option<u16>,
}

impl ParticleApex {
    /// Advances the phase after velocity integration and before contact response.
    ///
    /// `vertical_velocity` uses Bevy world units per second, positive upward.
    /// The returned flag requests retirement when the fade duration is exhausted.
    pub(crate) fn advance(
        &mut self,
        vertical_velocity: f32,
        modulation: &mut SpriteModulation,
    ) -> bool {
        modulation.previous = modulation.current;
        self.age = match self.age {
            Some(age) => Some(age + 1),
            None if vertical_velocity <= 0.0 => Some(1),
            None => None,
        };
        if let Some(age) = self.age {
            if age >= self.ticks {
                return true;
            }
            let level = 1.0 - f32::from(age) / f32::from(self.ticks);
            // Fade RGB while preserving the texture's opacity and the declared blending policy.
            modulation.current = Vec4::new(level, level, level, 1.0);
        }
        false
    }
}
