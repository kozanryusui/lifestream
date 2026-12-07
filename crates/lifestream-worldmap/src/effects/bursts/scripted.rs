//! Defines world-space motion for script-selected nonradial particles.
//!
//! The near and distant airborne patterns contain final camera-dependent Y offsets.

use super::{EmissionHeading, EmissionSpec};
use crate::effects::EffectKind;
use bevy::prelude::*;

/// Smoke origin and motion in world units.
pub(super) const SMOKE: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::RisingSmoke,
    offset: Vec3::new(0.0, 0.0, 500.0),
    velocity: Vec3::new(0.0, 120.0, 0.0),
    gravity: 20.0,
    heading: EmissionHeading::Randomized,
}];

/// Trail origin and motion in world units.
pub(super) const TRAIL: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::FallingTrail,
    offset: Vec3::new(0.0, 300.0, -1000.0),
    velocity: Vec3::new(0.0, 20.0, -10.0),
    gravity: 1.0,
    heading: EmissionHeading::Spread,
}];

/// Sprite a origin and motion in world units.
pub(super) const SPRITE_A: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptBurstA,
    offset: Vec3::new(30.0, 400.0, 500.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Sprite b origin and motion in world units.
pub(super) const SPRITE_B: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptBurstB,
    offset: Vec3::new(30.0, 400.0, 500.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Spark origin and motion in world units.
pub(super) const SPARK: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::RisingSpark,
    offset: Vec3::new(0.0, 0.0, 0.0),
    velocity: Vec3::new(0.0, 50.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air A at near camera height in world units.
pub(super) const AIR_A_NEAR: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirA,
    offset: Vec3::new(0.0, 300.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air A at distant camera height in world units.
pub(super) const AIR_A_DISTANT: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirA,
    offset: Vec3::new(0.0, 600.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air B at near camera height in world units.
pub(super) const AIR_B_NEAR: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirB,
    offset: Vec3::new(0.0, 300.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air B at distant camera height in world units.
pub(super) const AIR_B_DISTANT: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirB,
    offset: Vec3::new(0.0, 600.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air C at near camera height in world units.
pub(super) const AIR_C_NEAR: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirC,
    offset: Vec3::new(0.0, 300.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air C at distant camera height in world units.
pub(super) const AIR_C_DISTANT: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirC,
    offset: Vec3::new(0.0, 600.0, -200.0),
    velocity: Vec3::new(0.0, 0.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air D at near camera height in world units.
pub(super) const AIR_D_NEAR: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirD,
    offset: Vec3::new(0.0, 300.0, -200.0),
    velocity: Vec3::new(0.0, 50.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];

/// Script air D at distant camera height in world units.
pub(super) const AIR_D_DISTANT: &[EmissionSpec] = &[EmissionSpec {
    effect: EffectKind::ScriptAirD,
    offset: Vec3::new(0.0, 600.0, -200.0),
    velocity: Vec3::new(0.0, 50.0, 0.0),
    gravity: 0.0,
    heading: EmissionHeading::Actor,
}];
