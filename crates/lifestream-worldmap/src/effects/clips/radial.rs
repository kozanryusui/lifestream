//! Defines radial particle clips and their authored atlas samples.
//!
//! Each clip contains only the frames reached by an active world effect.

use super::super::{
    EffectBehavior, EffectDefinition, EffectFrame, EffectPalette, EffectPlane, WorldBlend,
};

/// Defines the north radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_NORTH: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [64, 128, 87, 143], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the northwest radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_NORTH_WEST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [95, 144, 72, 167], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the west radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_WEST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [256.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [63, 64, 48, 87], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the southwest radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_SOUTH_WEST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [95, 167, 72, 144], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the south radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_SOUTH: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [64, 143, 87, 128], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the southeast radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_SOUTH_EAST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [72, 167, 95, 144], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the east radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_EAST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [256.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [48, 64, 63, 87], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};

/// Defines the northeast radial sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RADIAL_NORTH_EAST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [512.0, 512.0],
    repeats: false,
    initial: EffectFrame { ticks: 30, uv: [72, 144, 95, 167], palette: EffectPalette::Radial, blend: WorldBlend::Additive, behavior: EffectBehavior::Pulse },
    following: &[
    ],
};
