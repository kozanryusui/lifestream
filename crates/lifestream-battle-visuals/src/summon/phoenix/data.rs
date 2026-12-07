//! Declares Phoenix's sparkle and orb sprites that no archive member supplies.
//!
//! The `effect_tables` utility writes these tables. Positions use native XYZ
//! in native model units; texture coordinates use texture-page pixels.

use lifestream_battle::authoring::table::{sprite, SpriteQuad};

/// Lists the sparkle sprite groups.
pub(super) static SPARKLE: [&[SpriteQuad]; 8] = [
    &[sprite!(47; [-16, -16] [32, 32]; [0, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [32, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [64, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [96, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [128, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [160, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [192, 0])],
    &[sprite!(47; [-16, -16] [32, 32]; [224, 0])],
];

/// Lists the small orb sprite group.
pub(super) static SMALL_ORB: [&[SpriteQuad]; 1] = [&[sprite!(47; [-16, -16] [32, 32]; [0, 0])]];
