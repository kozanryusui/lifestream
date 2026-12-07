//! Defines the eight radial offsets and outward velocities in world units.
//!
//! The actor heading rotates each X/Z direction at emission.

use super::{EmissionHeading, EmissionSpec};
use crate::effects::EffectKind;
use bevy::prelude::*;

/// Eight sprites surrounding the actor in world X/Z units.
pub(super) const RADIAL: &[EmissionSpec] = &[
    EmissionSpec {
        effect: EffectKind::RadialNorth,
        offset: Vec3::new(0.0, 0.0, 500.0),
        velocity: Vec3::new(0.0, 0.0, 30.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialSouth,
        offset: Vec3::new(0.0, 0.0, -500.0),
        velocity: Vec3::new(0.0, 0.0, -30.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialNorthEast,
        offset: Vec3::new(353.0, 0.0, 353.0),
        velocity: Vec3::new(21.0, 0.0, 21.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialNorthWest,
        offset: Vec3::new(353.0, 0.0, -353.0),
        velocity: Vec3::new(21.0, 0.0, -21.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialSouthWest,
        offset: Vec3::new(-353.0, 0.0, -353.0),
        velocity: Vec3::new(-21.0, 0.0, -21.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialSouthEast,
        offset: Vec3::new(-353.0, 0.0, 353.0),
        velocity: Vec3::new(-21.0, 0.0, 21.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialEast,
        offset: Vec3::new(500.0, 0.0, 0.0),
        velocity: Vec3::new(30.0, 0.0, 0.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
    EmissionSpec {
        effect: EffectKind::RadialWest,
        offset: Vec3::new(-500.0, 0.0, 0.0),
        velocity: Vec3::new(-30.0, 0.0, 0.0),
        gravity: 0.0,
        heading: EmissionHeading::Actor,
    },
];
