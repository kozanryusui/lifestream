//! Fixed-advance menu glyph resources live here.
//!
//! [`FixedMenuGlyphResource`] maps semantic glyph choices to placement records
//! containing palette-bound battle-window sprites and their native
//! menu-space advance. Menu callers choose a [`FixedMenuGlyph`] without
//! depending on atlas coordinates, texture pages, raw glyph codes, or palette
//! indices.

use lifestream_ui::resources::palette_sprite::{load_palette_sprite, BattleWindowPage};
use lifestream_ui::{
    atlas::{UiAtlasSprite, UiAtlasUv, UiPaletteSprite, UiResourceAtlas},
    UiDeltaHighRes,
};

use anyhow::{anyhow, Result};

/// Source width and height of a fixed menu glyph in texture pixels.
const SOURCE_SIZE: usize = 16;
/// Display width and height of a fixed menu glyph in logical UI pixels.
const DISPLAY_SIZE: f32 = 8.0;
/// Compact fixed-glyph origin advance in high-resolution menu pixels.
const COMPACT_ADVANCE: i32 = 13;
/// Battle-window palette index used by the cyan party-stat labels.
const CYAN_PALETTE_INDEX: usize = 5;

/// Identifies a fixed-advance menu glyph.
#[derive(Debug, Clone, Copy)]
pub enum FixedMenuGlyph {
    /// White lowercase p used after experience totals.
    ExperienceSuffix,
    /// Uppercase H stored as raw glyph code `0xBB`.
    UppercaseH,
    /// Uppercase L stored as raw glyph code `0xBF`.
    UppercaseL,
    /// Uppercase M stored as raw glyph code `0xC0`.
    UppercaseM,
    /// Uppercase P stored as raw glyph code `0xC3`.
    UppercaseP,
    /// Uppercase V stored as raw glyph code `0xC9`.
    UppercaseV,
}

/// Provides a fixed-menu sprite and its horizontal placement advance.
#[derive(Debug, Clone)]
pub struct FixedMenuGlyphPlacement {
    /// Palette-bound glyph sprite sized in logical UI pixels.
    pub sprite: UiPaletteSprite,
    /// Origin displacement in high-resolution menu pixels.
    pub advance: UiDeltaHighRes,
}

/// Stores palette-bound fixed-menu glyph sprites selected by [`FixedMenuGlyph`].
#[derive(Debug)]
pub(crate) struct FixedMenuGlyphResource {
    /// Experience suffix sized in logical UI pixels with battle-window palette 7.
    experience_suffix: FixedMenuGlyphPlacement,
    /// Uppercase H sprite in logical UI pixels with battle-window palette `5`.
    uppercase_h: FixedMenuGlyphPlacement,
    /// Uppercase L sprite in logical UI pixels with battle-window palette `5`.
    uppercase_l: FixedMenuGlyphPlacement,
    /// Uppercase M sprite in logical UI pixels with battle-window palette `5`.
    uppercase_m: FixedMenuGlyphPlacement,
    /// Uppercase P sprite in logical UI pixels with battle-window palette `5`.
    uppercase_p: FixedMenuGlyphPlacement,
    /// Uppercase V sprite in logical UI pixels with battle-window palette `5`.
    uppercase_v: FixedMenuGlyphPlacement,
}

impl FixedMenuGlyphResource {
    /// Returns the palette-bound sprite selected by `glyph`.
    pub(crate) fn placement(&self, glyph: &FixedMenuGlyph) -> &FixedMenuGlyphPlacement {
        match glyph {
            FixedMenuGlyph::ExperienceSuffix => &self.experience_suffix,
            FixedMenuGlyph::UppercaseH => &self.uppercase_h,
            FixedMenuGlyph::UppercaseL => &self.uppercase_l,
            FixedMenuGlyph::UppercaseM => &self.uppercase_m,
            FixedMenuGlyph::UppercaseP => &self.uppercase_p,
            FixedMenuGlyph::UppercaseV => &self.uppercase_v,
        }
    }
}

/// Builds fixed-menu glyph sprites from the unified UI atlas.
pub(super) fn load_fixed_menu_glyphs(atlas: &UiResourceAtlas) -> Result<FixedMenuGlyphResource> {
    let material = atlas
        .material_for_battle_window_palette(CYAN_PALETTE_INDEX)
        .ok_or_else(|| anyhow!("cyan fixed-menu glyph palette is missing"))?
        .clone();
    let create_sprite = |raw_code: u8| {
        let source_x = atlas
            .btl_win_a_x_offset()
            .saturating_add(usize::from(raw_code & 0x0F).saturating_mul(SOURCE_SIZE));
        let source_y = atlas
            .battle_window_second_row_y_offset()
            .saturating_add(usize::from(raw_code >> 4).saturating_mul(SOURCE_SIZE));
        FixedMenuGlyphPlacement {
            sprite: UiPaletteSprite {
                sprite: UiAtlasSprite {
                    uv: UiAtlasUv::from_rect(
                        source_x as f32 + 0.5,
                        source_y as f32 + 0.5,
                        SOURCE_SIZE as f32 - 1.0,
                        SOURCE_SIZE as f32 - 1.0,
                        atlas.width() as f32,
                        atlas.height() as f32,
                    ),
                    width: DISPLAY_SIZE,
                    height: DISPLAY_SIZE,
                },
                material: material.clone(),
            },
            advance: UiDeltaHighRes::new(COMPACT_ADVANCE, 0),
        }
    };

    Ok(FixedMenuGlyphResource {
        experience_suffix: FixedMenuGlyphPlacement {
            // Virtual x=0xF8 selects page B at texture x=2*0xF8-256=240.
            sprite: load_palette_sprite(atlas, BattleWindowPage::B, 7, 240, 16, 16, 8.0)?,
            advance: UiDeltaHighRes::new(16, 0),
        },
        uppercase_h: create_sprite(0xBB),
        uppercase_l: create_sprite(0xBF),
        uppercase_m: create_sprite(0xC0),
        uppercase_p: create_sprite(0xC3),
        uppercase_v: create_sprite(0xC9),
    })
}
