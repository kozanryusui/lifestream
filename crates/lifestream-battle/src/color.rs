//! Converts the original's raw color bytes and fade words to display factors.
//!
//! Effect definitions read raw RGB bytes, Q12 fade words and control words
//! from the original routines. These functions convert them with one rule
//! each, so every definition draws the same raw value the same way. All are
//! `const` so static color tables can use them.
//!
//! | Function | Raw input | Rule |
//! | --- | --- | --- |
//! | [`modulation`] | Textured RGB byte | `2b / 255` below `0x80`, `1.0` from `0x80`, `0.0` below zero |
//! | [`flat`] | Untextured RGB byte | `b / 255`, clamped to `0..=1` |
//! | [`stage_weight`] | Q12 stage fade | `min(f >> 4, 255) / 255`, `0.0` below zero |
//! | [`inverse_level`] | Inverse control word | `(255 - (w >> 4)) / 255`, clamped to `0..=1` |
//! | [`keep`] | Kept color factor | `display_mix` toward black that keeps the factor |
//! | [`control_mix`] | Mesh fade control word | `display_mix` toward black that keeps `(255 - (w >> 4)) & 255` of 255 |
//!
//! Textured drawing modulates the texture by the vertex color with `0x80` as
//! the neutral value, so a raw byte doubles before it reaches the display and
//! saturates from `0x80`. Untextured lines and polygons use the byte unchanged.

use bevy::prelude::*;

/// Converts a raw textured-modulation byte to a display factor.
///
/// Bytes below `0x80` double: `2b / 255`. Bytes from `0x80` keep the texture
/// color (`1.0`). Negative values give `0.0`.
pub const fn modulation(raw: i32) -> f32 {
    if raw <= 0 {
        0.0
    } else if raw >= 0x80 {
        1.0
    } else {
        (2 * raw) as f32 / 255.0
    }
}

/// Applies [`modulation`] to each lane of a raw RGB triple.
pub const fn modulation_rgb(raw: IVec3) -> Vec3 {
    Vec3::new(modulation(raw.x), modulation(raw.y), modulation(raw.z))
}

/// Converts a raw untextured RGB byte to a display factor: `b / 255`, clamped to `0..=1`.
pub const fn flat(raw: i32) -> f32 {
    if raw <= 0 {
        0.0
    } else if raw >= 0xff {
        1.0
    } else {
        raw as f32 / 255.0
    }
}

/// Applies [`flat`] to each lane of a raw RGB triple.
pub const fn flat_rgb(raw: IVec3) -> Vec3 {
    Vec3::new(flat(raw.x), flat(raw.y), flat(raw.z))
}

/// Converts a Q12 stage fade word to a mix weight: `min(f >> 4, 255) / 255`.
///
/// Negative words give `0.0`; `0x1000` and above give `1.0`.
pub const fn stage_weight(fade: i32) -> f32 {
    flat(fade >> 4)
}

/// Converts a mesh inverse control word to the color factor it keeps: `(255 - (w >> 4)) / 255`.
///
/// The word is a signed 16-bit field. Quarters `w >> 4` of `0x100` and above
/// keep nothing; negative quarters keep the full color.
pub const fn inverse_level(word: i32) -> f32 {
    flat(255 - ((word as i16) as i32 >> 4))
}

/// Converts a mesh fade control word to a `display_mix` toward black.
///
/// The word is a signed 16-bit field. Its quarter `q = w >> 4` keeps
/// `(255 - q) & 255` of 255 below `0x100` and nothing from `0x100`. Negative
/// quarters wrap through the `& 255`, unlike [`inverse_level`]: `q = -1`
/// keeps nothing.
pub const fn control_mix(word: i32) -> Vec4 {
    let quarter = (word as i16 as i32) >> 4;
    let kept = if quarter < 256 {
        (255 - quarter) & 255
    } else {
        0
    };
    Vec4::new(0.0, 0.0, 0.0, 1.0 - kept as f32 / 255.0)
}

/// Returns a mesh `display_mix` that keeps `factor` of the source color: `(0, 0, 0, 1 - factor)`.
///
/// `factor` must lie in `0..=1`; 1 keeps the color and 0 draws black.
pub const fn keep(factor: f32) -> Vec4 {
    Vec4::new(0.0, 0.0, 0.0, 1.0 - factor)
}
