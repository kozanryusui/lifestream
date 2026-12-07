//! Owns gameplay random draws for an accepted battle scene.
//!
//! Construction seeds the stream before starting gauges are selected. ATB, AI
//! and resolution consume it in fixed execution order. Presentation uses other
//! streams so render frequency cannot change combat draws.
//!
//! The sequence is fixed by its seed on purpose: the inspector passes a seed
//! to replay a battle. A game battle draws its seed from the application
//! generator.

use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Retains the gameplay random stream until its battle root retires.
#[derive(Component)]
pub(crate) struct BattleRandom {
    /// Scene-owned generator consumed by fixed-clock combat operations.
    pub rng: SmallRng,
}
