//! Declares DENGEKI's flash and ring quads that no archive member supplies.
//!
//! Both quads read the `GRAVIR03` page. Positions use sprite units around the
//! request corner; texture coordinates use texture pixels.

use lifestream_battle::authoring::table::{sprite, SpriteQuad};

/// Lists the flash quad: corner `(-64, -64)`, extent 127, texture origin `(0, 64)`.
pub(super) static FLASH: [&[SpriteQuad]; 1] = [&[sprite!(0; [-64, -64] [127, 127]; [0, 64])]];

/// Lists the ring quad: corner `(-16, -16)`, extent 31, texture origin `(128, 64)`.
pub(super) static RING: [&[SpriteQuad]; 1] = [&[sprite!(0; [-16, -16] [31, 31]; [128, 64])]];
