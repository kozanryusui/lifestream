//! Defines the upgraded Highwind's booster particle clips and their authored atlas samples.
//!
//! Each clip is a single frame that lives one tick; the emitter cycles the
//! phases with the world tick.

use super::super::{
    EffectBehavior, EffectDefinition, EffectFrame, EffectPalette, EffectPlane, WorldBlend,
};

/// Defines booster flame frame 106 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_STRAIGHT_0: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [48, 48, 63, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 107 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_STRAIGHT_1: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [64, 48, 79, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 108 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_STRAIGHT_2: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [80, 48, 95, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 109 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_MIRRORED_0: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [63, 48, 48, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 110 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_MIRRORED_1: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [79, 48, 64, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 111 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_MIRRORED_2: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [95, 48, 80, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 112 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_REAR_0: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [96, 48, 111, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 113 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_REAR_1: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [112, 48, 127, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster flame frame 114 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_REAR_2: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [128.0, 128.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [128, 48, 143, 63], palette: EffectPalette::Booster, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 123 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_0: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [144, 48, 159, 63], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 124 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_1: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [160, 48, 175, 63], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 125 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_2: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [176, 48, 191, 63], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 126 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_3: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [175, 48, 160, 63], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 127 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_4: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [159, 48, 144, 63], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};

/// Defines booster glow frame 128 in world units and source atlas pixels.
#[rustfmt::skip]
pub(super) static BOOSTER_GLOW_5: EffectDefinition = EffectDefinition {
    plane: EffectPlane::Billboard,
    initial_size: [160.0, 160.0],
    repeats: false,
    initial: EffectFrame { ticks: 1, uv: [176, 64, 191, 79], palette: EffectPalette::BoosterGlow, blend: WorldBlend::Additive, behavior: EffectBehavior::Still },
    following: &[
    ],
};
