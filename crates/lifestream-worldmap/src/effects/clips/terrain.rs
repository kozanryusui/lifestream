//! Defines terrain particle clips and their authored atlas samples.
//!
//! Each clip contains only the frames reached by an active world effect.

use super::super::{
    EffectBehavior, EffectDefinition, EffectFrame, EffectPalette, EffectPlane, WorldBlend,
};

/// Defines the left footprint clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static FOOTSTEP_LEFT: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [64.0, 64.0],
    repeats: false,
    initial: EffectFrame { ticks: 127, uv: [56, 0, 63, 15], palette: EffectPalette::Footprint, blend: WorldBlend::Half, behavior: EffectBehavior::ErodeDark },
    following: &[
    ],
};

/// Defines the right footprint clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static FOOTSTEP_RIGHT: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [64.0, 64.0],
    repeats: false,
    initial: EffectFrame { ticks: 127, uv: [48, 0, 55, 15], palette: EffectPalette::Footprint, blend: WorldBlend::Half, behavior: EffectBehavior::ErodeDark },
    following: &[
    ],
};

/// Defines the rising spark clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RISING_SPARK: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 10, uv: [192, 0, 255, 63], palette: EffectPalette::Spark, blend: WorldBlend::Additive, behavior: EffectBehavior::FadeExpand },
    following: &[
    ],
};

/// Defines the terrain puff clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static TERRAIN_PUFF: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [0, 64, 7, 71], palette: EffectPalette::TerrainPuff, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [8, 64, 15, 71], palette: EffectPalette::TerrainPuff, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [16, 64, 23, 71], palette: EffectPalette::TerrainPuff, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [24, 64, 31, 71], palette: EffectPalette::TerrainPuff, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [32, 64, 39, 71], palette: EffectPalette::TerrainPuff, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    ],
};

/// Defines the forest sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static FOREST_SPRITE: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [0, 104, 15, 119], palette: EffectPalette::ForestSprite, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [16, 104, 31, 127], palette: EffectPalette::ForestSprite, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [32, 104, 47, 119], palette: EffectPalette::ForestSprite, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [48, 104, 63, 119], palette: EffectPalette::ForestSprite, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [64, 104, 79, 119], palette: EffectPalette::ForestSprite, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the dust trail clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static DUST_TRAIL: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [0, 128, 15, 143], palette: EffectPalette::DustTrail, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [16, 128, 31, 143], palette: EffectPalette::DustTrail, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [32, 128, 47, 143], palette: EffectPalette::DustTrail, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the ship wake clip, frames 64 through 67, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SHIP_WAKE: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [128, 0, 143, 15], palette: EffectPalette::ShipWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [144, 0, 159, 15], palette: EffectPalette::ShipWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [160, 0, 175, 15], palette: EffectPalette::ShipWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [176, 0, 191, 15], palette: EffectPalette::ShipWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the Submarine bubble clip, frames 60 through 63, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SUBMARINE_BUBBLE: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [64, 0, 79, 15], palette: EffectPalette::SubmarineBubble, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [80, 0, 95, 15], palette: EffectPalette::SubmarineBubble, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [96, 0, 111, 15], palette: EffectPalette::SubmarineBubble, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [112, 0, 127, 15], palette: EffectPalette::SubmarineBubble, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the Submarine wake frame 115 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SUBMARINE_WAKE_0: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [128, 32, 143, 47], palette: EffectPalette::Booster, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[],
};

/// Defines the Submarine wake frame 116 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SUBMARINE_WAKE_1: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [144, 32, 159, 47], palette: EffectPalette::Booster, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[],
};

/// Defines the Submarine wake frame 117 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SUBMARINE_WAKE_2: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [160, 32, 175, 47], palette: EffectPalette::Booster, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[],
};

/// Defines the Submarine wake frame 118 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SUBMARINE_WAKE_3: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [192.0, 192.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [176, 32, 191, 47], palette: EffectPalette::Booster, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[],
};

/// Defines the Tiny Bronco wake clip, frames 30 through 33, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BRONCO_WAKE: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [0, 88, 15, 103], palette: EffectPalette::BroncoWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [16, 88, 31, 103], palette: EffectPalette::BroncoWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [32, 88, 47, 103], palette: EffectPalette::BroncoWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [48, 88, 63, 103], palette: EffectPalette::BroncoWake, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the Buggy forest clip, frames 49 through 52, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BUGGY_FOREST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [384.0, 384.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [0, 200, 23, 223], palette: EffectPalette::BuggyForest, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [24, 200, 47, 223], palette: EffectPalette::BuggyForest, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [48, 200, 71, 223], palette: EffectPalette::BuggyForest, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [72, 200, 95, 223], palette: EffectPalette::BuggyForest, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the Buggy splash clip, frames 53 through 55, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BUGGY_SPLASH: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [96, 224, 119, 247], palette: EffectPalette::BuggySplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [120, 224, 143, 247], palette: EffectPalette::BuggySplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [144, 224, 167, 247], palette: EffectPalette::BuggySplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the Buggy dust clip, frames 56 through 59, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BUGGY_DUST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [0, 224, 23, 247], palette: EffectPalette::BuggyDust, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [24, 224, 47, 247], palette: EffectPalette::BuggyDust, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [48, 224, 71, 247], palette: EffectPalette::BuggyDust, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [72, 224, 95, 247], palette: EffectPalette::BuggyDust, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the chocobo footprint clip, frame 12, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static CHOCOBO_FOOTPRINT: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Ground,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 127, uv: [0, 0, 15, 15], palette: EffectPalette::ChocoboFootprint, blend: WorldBlend::Half, behavior: EffectBehavior::ErodeDark },
    following: &[
    ],
};

/// Defines the chocobo snow clip, frames 13 through 15, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static CHOCOBO_SNOW: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [0, 48, 15, 63], palette: EffectPalette::ChocoboSnow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [16, 48, 31, 63], palette: EffectPalette::ChocoboSnow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [32, 48, 47, 63], palette: EffectPalette::ChocoboSnow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    ],
};

/// Defines the chocobo dust clip, frames 16 through 18, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static CHOCOBO_DUST: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [0, 16, 15, 31], palette: EffectPalette::ChocoboDust, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [16, 16, 31, 31], palette: EffectPalette::ChocoboDust, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 3, uv: [32, 16, 47, 31], palette: EffectPalette::ChocoboDust, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    ],
};

/// Defines the chocobo splash clip, frames 45 through 48, in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static CHOCOBO_SPLASH: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 2, uv: [0, 168, 23, 199], palette: EffectPalette::ChocoboSplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 2, uv: [24, 168, 47, 199], palette: EffectPalette::ChocoboSplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [48, 168, 71, 199], palette: EffectPalette::ChocoboSplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 2, uv: [72, 168, 95, 199], palette: EffectPalette::ChocoboSplash, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};
