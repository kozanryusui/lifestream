//! Defines scripted particle clips and their authored atlas samples.
//!
//! Each clip contains only the frames reached by an active world effect.

use super::super::{
    EffectBehavior, EffectDefinition, EffectFrame, EffectPalette, EffectPlane, WorldBlend,
};

/// Defines the first airborne script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_AIR_A: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [48, 16, 63, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [64, 16, 79, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [80, 16, 95, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [96, 16, 111, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [112, 16, 127, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [128, 16, 143, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the second airborne script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_AIR_B: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [144, 16, 159, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 1, uv: [160, 16, 175, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [176, 16, 191, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 1, uv: [160, 16, 175, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the third airborne script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_AIR_C: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [144, 16, 159, 31], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines the fourth airborne script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_AIR_D: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: false,
    initial: EffectFrame { ticks: 3, uv: [80, 32, 95, 47], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 3, uv: [96, 32, 111, 47], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 3, uv: [112, 32, 127, 47], palette: EffectPalette::ScriptAir, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    ],
};

/// Defines the rising smoke clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static RISING_SMOKE: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [384.0, 384.0],
    repeats: false,
    initial: EffectFrame { ticks: 4, uv: [64, 64, 87, 87], palette: EffectPalette::Smoke, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 4, uv: [88, 64, 111, 87], palette: EffectPalette::Smoke, blend: WorldBlend::Half, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 4, uv: [112, 64, 143, 95], palette: EffectPalette::Smoke, blend: WorldBlend::Half, behavior: EffectBehavior::FadeSlow },
        EffectFrame { ticks: 4, uv: [144, 64, 175, 95], palette: EffectPalette::Smoke, blend: WorldBlend::Half, behavior: EffectBehavior::FadeSlow },
    ],
};

/// Defines the falling trail clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static FALLING_TRAIL: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [384.0, 384.0],
    repeats: false,
    initial: EffectFrame { ticks: 20, uv: [192, 64, 223, 95], palette: EffectPalette::Trail, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
        EffectFrame { ticks: 20, uv: [224, 64, 255, 95], palette: EffectPalette::Trail, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
        EffectFrame { ticks: 40, uv: [192, 96, 223, 127], palette: EffectPalette::Trail, blend: WorldBlend::Additive, behavior: EffectBehavior::FadeFast },
    ],
};

/// Defines the first repeating script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_BURST_A: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [88.0, 88.0],
    repeats: true,
    initial: EffectFrame { ticks: 1, uv: [112, 96, 143, 127], palette: EffectPalette::BurstA, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
    following: &[
        EffectFrame { ticks: 1, uv: [144, 96, 175, 127], palette: EffectPalette::BurstA, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 1, uv: [112, 128, 143, 159], palette: EffectPalette::BurstA, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 1, uv: [144, 128, 175, 159], palette: EffectPalette::BurstA, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
    ],
};

/// Defines the second repeating script sprite clip in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static SCRIPT_BURST_B: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [256.0, 256.0],
    repeats: true,
    initial: EffectFrame { ticks: 2, uv: [224, 224, 255, 255], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
    following: &[
        EffectFrame { ticks: 2, uv: [192, 224, 223, 255], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [224, 192, 255, 223], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [192, 192, 223, 223], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [224, 160, 255, 191], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [192, 160, 223, 191], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [224, 128, 255, 159], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
        EffectFrame { ticks: 2, uv: [192, 128, 223, 159], palette: EffectPalette::BurstB, blend: WorldBlend::Additive, behavior: EffectBehavior::SizeCycle },
    ],
};
