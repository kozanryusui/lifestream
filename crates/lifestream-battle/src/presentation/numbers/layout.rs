//! Arranges battle result glyphs around a projected attachment point.
//!
//! Resolution outcomes select palette-bound UI sprites. Layout returns top-left
//! offsets in logical UI pixels; projection and lifetime remain with number playback.

use crate::action::result::{HitOutcome, ResourceKind};
use crate::art::BattleResultGlyphs;
use lifestream_ui::atlas::UiPaletteSprite;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Places a palette-bound result sprite relative to its projected anchor.
pub(super) struct GlyphPlacement {
    /// Common UI sprite and material retained until number spawning.
    pub sprite: UiPaletteSprite,
    /// Top-left offset in logical UI pixels, with positive Y downward.
    pub position: Vec2,
}

/// Selects result sprites and reproduces their fixed digit advances.
pub(super) fn prepare(
    outcome: &HitOutcome,
    glyphs: &BattleResultGlyphs,
) -> Result<Vec<GlyphPlacement>> {
    let mut placements = Vec::new();
    match outcome {
        HitOutcome::Miss => placements.push(GlyphPlacement {
            sprite: glyphs.damage.miss.clone(),
            position: Vec2::new(-12.0, 0.0),
        }),
        HitOutcome::Death => placements.push(GlyphPlacement {
            sprite: glyphs.damage.death.clone(),
            position: Vec2::new(-16.0, 0.0),
        }),
        HitOutcome::FullRestoration => {
            for (sprite, x) in glyphs.healing.restoration.iter().zip([-24.0, 8.0]) {
                placements.push(GlyphPlacement {
                    sprite: sprite.clone(),
                    position: Vec2::new(x, 0.0),
                });
            }
        }
        HitOutcome::Amount {
            points,
            resource,
            healing,
            ..
        } => {
            ensure!(*points <= 9999, "battle number exceeds four digits");
            let sprites = if *healing {
                &glyphs.healing
            } else {
                &glyphs.damage
            };
            let digits = points.to_string();
            let initial_offset = 4.0 * digits.len() as f32;
            for (index, byte) in digits.bytes().rev().enumerate() {
                let sprite = sprites
                    .digits
                    .get(usize::from(byte - b'0'))
                    .context("result decimal digit is absent")?;
                placements.push(GlyphPlacement {
                    sprite: sprite.clone(),
                    position: Vec2::new(-8.0 + initial_offset - 9.0 * index as f32, 0.0),
                });
            }
            if matches!(resource, ResourceKind::Mp) {
                placements.push(GlyphPlacement {
                    sprite: sprites.mp.clone(),
                    position: Vec2::new(initial_offset + 1.0, 6.0),
                });
            }
        }
        HitOutcome::NoNumber | HitOutcome::Reflected => {}
    }
    Ok(placements)
}
