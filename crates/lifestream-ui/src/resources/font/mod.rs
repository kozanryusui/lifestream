//! Bitmap font metrics, glyph UV helpers, and fixed-width number glyphs live here.
//!
//! FF7 uses bitmap fonts stored in the `menu` LGP archive. Two texture
//! variants exist:
//!
//! - **Split** (`usfont_a_h.tex` + `usfont_b_h.tex`): Two 256x256 halves
//!   that form a single 512x256 atlas at 2x resolution (24x24 cells).
//!   The left half (A) and right half (B) together use the same 21-column
//!   grid layout used by menu font metrics. Covers rows 0-9 (glyphs 0-209).
//!
//! [`crate::resources::GuiResources`] owns the decoded `window.bin`
//! glyph metrics together with the atlas texture and palette material handles.
//! This module owns metric loading, glyph UV calculation, and fixed-width
//! number metadata sourced from the battle-window font pages.

use crate::{
    atlas::{UiAtlasSprite, UiAtlasUv, UiGlyphMaterial, UiResourceAtlas},
    color::UiColorMaterial,
    resources::{FontColor, GuiResources, UiArtSet, UiArtVariants, LOW_DIGIT_STRETCH},
    text::layout::GlyphImage,
};
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, Result};
use bevy::prelude::Handle;
use lifestream_formats::common::text::{
    glyph_byte,
    japanese::{japanese_glyph, JapaneseGlyph},
    Character,
};
use lifestream_formats::ui::{AtlasRect, WindowBin};
use log::info;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Glyph of the question mark, which draws characters that the font does not show.
const UNKNOWN_GLYPH: u8 = 0x1F;

/// Number of glyph columns in the font atlas grid.
const COLUMNS: u32 = 21;

/// Logical pixel size of each rendered glyph cell.
const SINGLE_CELL: f32 = 12.0;

/// Pixel size of each glyph cell in the combined split texture.
const SPLIT_CELL: f32 = 24.0;

/// Number of glyph rows covered by the split textures.
const SPLIT_MAX_ROWS: u32 = 10;

/// Glyph indices below this threshold have hi-res versions in split textures.
const SPLIT_GLYPH_LIMIT: u32 = COLUMNS * SPLIT_MAX_ROWS; // 210

/// Lists the pre-advance and width of glyphs whose `window.bin` metrics do not fit the font art.
///
/// Every value is in logical UI pixels and applies to every installation:
///
/// - `Ä`, `Å`, `Ç`, `É` and `Ñ` take the metrics of their plain letters. The
///   2013 widths leave a gap after them. This differs from the original.
/// - `M`, `W`, `m`, `w`, `Ö`, `Ü`, `1` and `:` keep the values of the 2013
///   release. The Steam release with Japanese holds smaller widths for the same
///   art, and the width crops the glyph, which cuts off `M` and `W`.
const GLYPH_METRICS: [(usize, u8, u8); 13] = [
    (0x11, 2, 7),  // 1
    (0x1a, 2, 5),  // :
    (0x2d, 0, 11), // M
    (0x37, 0, 11), // W
    (0x4d, 0, 11), // m
    (0x57, 0, 11), // w
    (0x60, 0, 9),  // Ä uses A.
    (0x61, 0, 9),  // Å uses A.
    (0x62, 0, 8),  // Ç uses C.
    (0x63, 0, 7),  // É uses E.
    (0x64, 0, 8),  // Ñ uses N.
    (0x65, 0, 9),  // Ö
    (0x66, 0, 8),  // Ü
];

/// Decoded `window.bin` glyph advance metrics for the font atlas.
///
/// Both fields are the unscaled `window.bin` values in logical UI pixels.
/// [`UiArtSet::text_advance_scale`] converts them into layout widths for a
/// draw context.
#[derive(Clone, Copy, Debug)]
pub struct GlyphMetrics {
    /// Horizontal offset applied before the glyph in logical UI pixels.
    pub pre_advance: f32,
    /// Width of the drawn glyph in logical UI pixels.
    pub draw_width: f32,
}

impl GlyphMetrics {
    /// Returns the cursor advance of the glyph in `art` contexts in logical UI pixels.
    pub fn advance(&self, art: &UiArtSet) -> f32 {
        (self.pre_advance + self.draw_width) * art.text_advance_scale()
    }
}

// ---------------------------------------------------------------------------
// Font helpers on GUI resources
// ---------------------------------------------------------------------------

/// Font that interprets the glyph bytes of a text.
///
/// The same bytes select different glyphs in each font. Scene code reads the font
/// of the active language from [`GuiResources::font`] and keeps it with text that
/// outlives a language change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFont {
    /// Font of the English, French, German and Spanish text encoding.
    Latin,
    /// Font of the Japanese text encoding.
    Japanese,
}

impl GuiResources {
    /// Returns the UV rect for a glyph in [`crate::atlas::UiResourceAtlas`].
    ///
    /// The UV is cropped to `draw_width` logical UI pixels from the left edge
    /// of the cell. The caller passes the sampled width that
    /// [`UiArtSet::text_source_scale`] gives for its context. The crop width
    /// doubles to match the 24-texel cells of the split texture.
    ///
    /// Returns [`None`] for glyphs outside the hi-res split atlas range.
    pub(crate) fn glyph_uv(&self, glyph_index: u8, draw_width: f32) -> Option<UiAtlasUv> {
        let idx = u32::from(glyph_index);
        if idx >= SPLIT_GLYPH_LIMIT {
            return None;
        }

        let col = idx % COLUMNS;
        let row = idx / COLUMNS;
        let scale = SPLIT_CELL / SINGLE_CELL;
        let uv = UiAtlasUv::from_cell_crop(
            col,
            row,
            SPLIT_CELL,
            draw_width * scale,
            self.atlas.width() as f32,
            self.atlas.height() as f32,
        );
        Some(uv)
    }

    /// Returns the glyph metrics for a printable text glyph.
    pub fn metrics(&self, glyph_index: u8) -> Option<&GlyphMetrics> {
        self.glyph_metrics.get(usize::from(glyph_index))
    }

    /// Returns `characters` with each ligature and tab byte replaced by what it draws in `font`.
    ///
    /// Japanese text uses `0xE0` to `0xE4` as glyphs of the first sheet, such as
    /// `0xE0` for the closing parenthesis. Latin text keeps the two tabs.
    pub(crate) fn resolve_font_bytes(
        &self,
        font: &TextFont,
        characters: &[Character],
    ) -> Vec<Character> {
        let mut resolved = Vec::with_capacity(characters.len());
        for character in characters {
            match (character, font) {
                (Character::Ligature(cell), TextFont::Japanese) => {
                    resolved.push(Character::Text(*cell))
                }
                (Character::TabWide, TextFont::Japanese) => resolved.push(Character::Text(0xE0)),
                (Character::Tab, TextFont::Japanese) => resolved.push(Character::Text(0xE1)),
                (Character::Ligature(_), TextFont::Latin) => resolved.extend(
                    character
                        .ligature_glyphs()
                        .iter()
                        .map(|glyph| Character::Text(*glyph)),
                ),
                (other, _) => resolved.push(other.clone()),
            }
        }
        resolved
    }

    /// Returns the image that a printable character draws in `font`, or `None` for other
    /// characters.
    ///
    /// A Lifestream string character without a glyph draws as a question mark.
    pub(crate) fn character_image(
        &self,
        font: &TextFont,
        character: &Character,
    ) -> Option<GlyphImage> {
        match (font, character) {
            (TextFont::Latin, Character::Text(glyph)) => Some(GlyphImage::Font(*glyph)),
            (TextFont::Latin, Character::Unicode(unicode)) => Some(GlyphImage::Font(
                glyph_byte(*unicode).unwrap_or(UNKNOWN_GLYPH),
            )),
            (TextFont::Japanese, Character::Text(cell)) => {
                Some(GlyphImage::Japanese(JapaneseGlyph {
                    page: 0,
                    cell: *cell,
                }))
            }
            (TextFont::Japanese, Character::ExtendedChar(prefix, cell)) => {
                JapaneseGlyph::extended(*prefix, *cell).map(GlyphImage::Japanese)
            }
            (TextFont::Japanese, Character::Unicode(unicode)) => japanese_glyph(*unicode)
                .or_else(|| japanese_glyph('?'))
                .map(GlyphImage::Japanese),
            _ => None,
        }
    }

    /// Returns the material of a Japanese font page in a text color, or `None` for other languages.
    pub fn sheet_material(&self, page: u8, color: &FontColor) -> Option<&Handle<UiColorMaterial>> {
        self.japanese.as_ref()?.material(page, color)
    }

    /// Returns the metrics of a glyph image, or `None` when it has none.
    pub(crate) fn image_metrics(&self, image: &GlyphImage) -> Option<GlyphMetrics> {
        match image {
            GlyphImage::Font(glyph) => self.metrics(*glyph).cloned(),
            GlyphImage::Japanese(glyph) => Some(GlyphMetrics {
                pre_advance: 0.0,
                draw_width: self.japanese.as_ref()?.width(glyph),
            }),
            GlyphImage::Button(_) => None,
        }
    }

    /// Returns the advance of the space glyph of `font` in logical UI pixels at the low art set.
    pub(crate) fn space_advance(&self, font: &TextFont) -> f32 {
        let space = self.character_image(font, &Character::Unicode(' '));
        space
            .and_then(|image| self.image_metrics(&image))
            .map_or(3.0, |metrics| metrics.draw_width)
    }

    /// Returns the screen-space size of a glyph cell in logical UI pixels.
    ///
    /// Always returns 12.0 regardless of texture resolution. Hi-res
    /// split textures use 24x24 pixel cells but render at the same
    /// 12x12 screen size as lo-res glyphs.
    pub(crate) fn cell_size(&self) -> f32 {
        SINGLE_CELL
    }
}

// ---------------------------------------------------------------------------
// Loading system
// ---------------------------------------------------------------------------

/// Loads font glyph metrics from the VFS.
///
/// Called during [`lifestream_app::state::AppState::LoadRequiredResources`] while
/// constructing [`GuiResources`].
pub(crate) fn load_glyph_metrics(vfs: &VFS) -> anyhow::Result<Vec<GlyphMetrics>> {
    let glyph_metrics = decode_glyph_metrics(vfs)?;
    info!("Font glyph metrics loaded: {}", glyph_metrics.len());
    Ok(glyph_metrics)
}

/// Loads glyph metrics from `window.bin`.
fn decode_glyph_metrics(vfs: &VFS) -> anyhow::Result<Vec<GlyphMetrics>> {
    let window_bin: WindowBin = vfs.get_parsed("ff7/data/lang/kernel/window.bin")?;
    let mut glyph_metrics = Vec::with_capacity(window_bin.glyph_widths.len());
    for i in 0..window_bin.glyph_widths.len() {
        let corrected = GLYPH_METRICS.iter().find(|(glyph, _, _)| *glyph == i);
        if let Some((_, pre_advance, draw_width)) = corrected {
            glyph_metrics.push(GlyphMetrics {
                pre_advance: f32::from(*pre_advance),
                draw_width: f32::from(*draw_width),
            });
        } else if let Some(m) = window_bin.glyph_metrics(i) {
            glyph_metrics.push(GlyphMetrics {
                pre_advance: f32::from(m.pre_advance),
                draw_width: f32::from(m.draw_width),
            });
        }
    }
    Ok(glyph_metrics)
}

mod number;

pub(in crate::resources) use number::load_numbers_from_unified_atlas;
pub use number::{NumberColor, NumberResource};
pub(crate) use number::{
    MULTIPLICATION_MARK_DISPLAY_SIZE, NUMBER_DIGIT_HEIGHT, NUMBER_DIGIT_WIDTH,
};
