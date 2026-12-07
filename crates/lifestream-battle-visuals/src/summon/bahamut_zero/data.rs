//! Declares Bahamut ZERO's bomb sprite groups that no archive member supplies.
//!
//! The `effect_tables` utility writes this table. Positions use sprite-plane
//! units; texture coordinates use texture-page pixels.

use lifestream_battle::authoring::table::{sprite, SpriteQuad};

/// Lists the bomb groups, one quad each, with the texture rectangle sizes the bomb renderer reads.
pub(super) static BOMB: [&[SpriteQuad]; 16] = [
    &[sprite!(172; [-32, -32] [64, 64]; [0, 0])],
    &[sprite!(172; [-32, -32] [64, 64]; [64, 0])],
    &[sprite!(172; [-32, -32] [64, 64]; [128, 0])],
    &[sprite!(172; [-32, -32] [64, 64] / [63, 64]; [192, 0])],
    &[sprite!(172; [-32, -32] [64, 64]; [0, 64])],
    &[sprite!(172; [-32, -32] [64, 64]; [64, 64])],
    &[sprite!(172; [-32, -32] [64, 64]; [128, 64])],
    &[sprite!(172; [-32, -32] [64, 64] / [63, 64]; [192, 64])],
    &[sprite!(172; [-32, -32] [64, 64]; [0, 128])],
    &[sprite!(172; [-32, -32] [64, 64]; [64, 128])],
    &[sprite!(172; [-32, -32] [64, 64]; [128, 128])],
    &[sprite!(172; [-32, -32] [64, 64] / [63, 64]; [192, 128])],
    &[sprite!(172; [-32, -32] [64, 64] / [64, 61]; [0, 192])],
    &[sprite!(172; [-32, -32] [64, 64] / [64, 61]; [64, 192])],
    &[sprite!(172; [-32, -32] [64, 64] / [64, 61]; [128, 192])],
    &[sprite!(172; [-32, -32] [64, 64] / [63, 61]; [192, 192])],
];
