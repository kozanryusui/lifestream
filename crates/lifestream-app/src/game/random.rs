//! Owns the application random generator.
//!
//! [`GamePlugin`](super::GamePlugin) seeds the generator once at boot from
//! operating-system entropy. Every random value without a reason to repeat
//! draws from it at the time it is needed.
//!
//! Only the battle crate keeps generators with a fixed seed, so that a seed
//! replays the same sequence:
//!
//! | Generator | Seed | Why the sequence is fixed |
//! | --- | --- | --- |
//! | Battle gameplay stream | A value drawn from [`GameRandom`] per battle | A battle replays from its seed in the inspector. |
//! | Effect invocations and gun fire | Entity identities | Effect presentation repeats in inspector captures, and combat draws stay independent of presentation. |
//! | Satan Slam breakup | A constant | The breakup frames are built once into a frame mesh. |

use bevy::prelude::*;
use rand::{rngs::SmallRng, SeedableRng};

/// Holds the random generator for the application lifetime.
///
/// Encounters, world scripts and effects, minigames, field effects and menu
/// growth draw from it each time they need a value. Battles draw their
/// gameplay seed from it.
#[derive(Resource)]
pub struct GameRandom {
    /// Generator seeded from operating-system entropy at boot.
    pub rng: SmallRng,
}

impl Default for GameRandom {
    /// Seeds the generator from operating-system entropy.
    fn default() -> Self {
        Self {
            rng: SmallRng::from_rng(&mut rand::rng()),
        }
    }
}
