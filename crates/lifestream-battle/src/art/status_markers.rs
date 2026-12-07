//! Supplies the Sleep and Silence icons and the countdown digits drawn above battle actors.
//!
//! Each glyph is a unit quad, so the marker presentation scales it to its
//! projected size. Each glyph has two source rectangles: the original samples
//! a taller rectangle when a quad grows to its minimum width and height.
//!
//! | Glyph | Page | Palette row | Source in high-resolution texels |
//! | --- | --- | --- | --- |
//! | Sleep frame `k` | C | 1 | `(0x80 + 0x20 * k, 0xc0)`, 30 wide |
//! | Silence frame `k` | C | 1 | `(0x80 + 0x20 * k, 0xde)`, 30 wide |
//! | Digit `d` | B | 7 | `(0x10 + 0x10 * d, 0)`, 14 wide |
//!
//! Icons are 30 texels high, or 32 at the minimum size. Digits are 14
//! texels high, or 16 at the minimum size. The original draws the battle
//! (`_l`) set, so digits sample the `_h` art narrowed by [`LOW_DIGIT_STRETCH`];
//! the icons have the same art in both sets.

use lifestream_ui::atlas::{UiGlyphMaterial, UiResourceAtlas};
use lifestream_ui::resources::palette_sprite::{load_palette_sprite_rect, BattleWindowPage};
use lifestream_ui::resources::LOW_DIGIT_STRETCH;

use anyhow::{anyhow, Result};
use bevy::prelude::*;

/// Holds the two unit quads of a status marker glyph.
pub(crate) struct MarkerGlyph {
    /// Unit quad that samples the ordinary source rectangle.
    pub projected: Handle<Mesh>,
    /// Unit quad that samples the taller source rectangle of a quad at its minimum size.
    pub expanded: Handle<Mesh>,
}

/// Status marker glyphs, loaded at boot and read by the status marker presentation.
#[derive(Resource)]
pub(crate) struct StatusMarkerSprites {
    /// Sleep icon frames in animation order.
    pub sleep: [MarkerGlyph; 4],
    /// Silence icon frames in animation order.
    pub silence: [MarkerGlyph; 4],
    /// Countdown digits 0 through 9.
    pub digits: [MarkerGlyph; 10],
    /// Palette row 1 material of the icons.
    pub icon_material: Handle<UiGlyphMaterial>,
    /// Palette row 7 material of the digits.
    pub digit_material: Handle<UiGlyphMaterial>,
}

/// Builds the status marker glyphs during boot after the shared UI atlas exists.
pub(super) fn load(
    atlas: &UiResourceAtlas,
    meshes: &mut Assets<Mesh>,
) -> Result<StatusMarkerSprites> {
    let mut quad = |page: BattleWindowPage,
                    palette: usize,
                    x: usize,
                    y: usize,
                    width: usize,
                    height: usize,
                    stretch: f32| {
        load_palette_sprite_rect(atlas, page, palette, x, y, width, height, 1.0, 1.0).map(
            |sprite| {
                (
                    meshes.add(sprite.sprite.stretched(stretch).build_quad_mesh()),
                    sprite.material,
                )
            },
        )
    };
    let mut icons = |y: usize| -> Result<(Vec<MarkerGlyph>, Handle<UiGlyphMaterial>)> {
        let mut glyphs = Vec::new();
        let mut material = None;
        for frame in 0..4 {
            let x = 0x80 + 0x20 * frame;
            let (projected, row) = quad(BattleWindowPage::C, 1, x, y, 30, 30, 1.0)?;
            let (expanded, _) = quad(BattleWindowPage::C, 1, x, y, 30, 32, 1.0)?;
            glyphs.push(MarkerGlyph {
                projected,
                expanded,
            });
            material = Some(row);
        }
        Ok((glyphs, material.ok_or_else(|| anyhow!("no icon frames"))?))
    };
    let (sleep, icon_material) = icons(0xc0)?;
    let (silence, _) = icons(0xde)?;
    let mut digits = Vec::new();
    let mut digit_material = None;
    for (digit, stretch) in LOW_DIGIT_STRETCH.iter().enumerate() {
        let x = 0x10 + 0x10 * digit;
        let (projected, row) = quad(BattleWindowPage::B, 7, x, 0, 14, 14, *stretch)?;
        let (expanded, _) = quad(BattleWindowPage::B, 7, x, 0, 14, 16, *stretch)?;
        digits.push(MarkerGlyph {
            projected,
            expanded,
        });
        digit_material = Some(row);
    }
    Ok(StatusMarkerSprites {
        sleep: sleep
            .try_into()
            .map_err(|_| anyhow!("Sleep icon frame count differs from four"))?,
        silence: silence
            .try_into()
            .map_err(|_| anyhow!("Silence icon frame count differs from four"))?,
        digits: digits
            .try_into()
            .map_err(|_| anyhow!("status digit count differs from ten"))?,
        icon_material,
        digit_material: digit_material.ok_or_else(|| anyhow!("no status digits"))?,
    })
}
