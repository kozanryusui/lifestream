//! Japanese font sheets, glyph widths and tinted materials.
//!
//! Japanese text selects cells of `jafont_1.tex` to `jafont_6.tex`. A sheet is
//! 1024 by 1024 RGBA pixels with 64 pixel cells, white glyphs and a black shadow.
//! [`GuiResources`](super::GuiResources) holds the font while Japanese is selected.
//!
//! `window.bin` holds no widths for these glyphs. The host program of the Steam
//! release holds a table for the first sheet that equals the glyph pixel width,
//! so [`JapaneseFont`] measures the sheets. The cells without pixels have the
//! width of the table's space cell.

use super::{sheet::sheet_image, FontColor};
use crate::{atlas::UiAtlasUv, color::UiColorMaterial};
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, ensure, Result};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::{
    common::text::japanese::{JapaneseGlyph, JAPANESE_PAGES},
    TEX,
};

/// Cell size of the sheets in texels.
const CELL: usize = 64;
/// Cells per sheet.
const CELLS: usize = 256;
/// Sheet size in texels.
const SHEET: usize = CELL * 16;
/// Lowest alpha that counts as a glyph pixel.
const INK_ALPHA: u8 = 41;
/// Width of a cell without pixels in texels, from the width table of the host program.
const EMPTY_CELL_WIDTH: u8 = 49;
/// Drawn size of a cell in logical UI pixels, the cell size of the other languages.
///
/// The height stays in every draw context except dialogs, which scale it. The width
/// follows the draw context, as the widths of the other languages do.
const CELL_SIZE: f32 = 12.0;
/// Bytes per texel of the sheets.
const TEXEL: usize = 4;

/// Font sheets of the Japanese language.
pub(crate) struct JapaneseFont {
    /// Sheet images in page order.
    sheets: Vec<Handle<Image>>,
    /// Materials by page and by [`FontColor::all`] position.
    materials: Vec<Vec<Handle<UiColorMaterial>>>,
    /// Glyph pixel widths in texels by page and cell.
    widths: Vec<[u8; CELLS]>,
}

impl JapaneseFont {
    /// Loads and measures the six sheets.
    ///
    /// Fails when a sheet is absent or does not hold 1024 by 1024 pixels.
    pub(super) fn load(
        vfs: &VFS,
        images: &mut Assets<Image>,
        materials: &mut Assets<UiColorMaterial>,
    ) -> Result<Self> {
        let mut font = Self {
            sheets: Vec::with_capacity(JAPANESE_PAGES),
            materials: Vec::with_capacity(JAPANESE_PAGES),
            widths: Vec::with_capacity(JAPANESE_PAGES),
        };
        for page in 1..=JAPANESE_PAGES {
            let path = format!("ff7/data/menu/jafont_{page}.tex");
            let tex: TEX = vfs
                .get_parsed(path.as_str())
                .map_err(|error| anyhow!("cannot load {path}: {error}"))?;
            let rgba = match tex.to_rgba_with_palette(0) {
                Some(rgba) => rgba,
                None => tex.rgba_data().to_vec(),
            };
            ensure!(
                rgba.len() == SHEET * SHEET * TEXEL,
                "{path} does not hold {SHEET} by {SHEET} pixels"
            );
            font.widths.push(measure(&rgba));
            let image = images.add(sheet_image(Image::new(
                Extent3d {
                    width: SHEET as u32,
                    height: SHEET as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                rgba,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            )));
            font.materials.push(
                FontColor::all()
                    .iter()
                    .map(|color| {
                        materials.add(UiColorMaterial {
                            color: tint(color),
                            texture: Some(image.clone()),
                            ..default()
                        })
                    })
                    .collect(),
            );
            font.sheets.push(image);
        }
        Ok(font)
    }

    /// Returns the glyph pixel width in logical UI pixels.
    pub(crate) fn width(&self, glyph: &JapaneseGlyph) -> f32 {
        self.widths
            .get(usize::from(glyph.page))
            .and_then(|page| page.get(usize::from(glyph.cell)))
            .map_or(0.0, |width| f32::from(*width) * CELL_SIZE / CELL as f32)
    }

    /// Returns the texture rectangle of a glyph, `width` logical UI pixels wide.
    pub(crate) fn uv(&self, glyph: &JapaneseGlyph, width: f32) -> UiAtlasUv {
        let (column, row) = (usize::from(glyph.cell) % 16, usize::from(glyph.cell) / 16);
        UiAtlasUv::from_rect(
            (column * CELL) as f32,
            (row * CELL) as f32,
            width * CELL as f32 / CELL_SIZE,
            CELL as f32,
            SHEET as f32,
            SHEET as f32,
        )
    }

    /// Returns the material of a page in a text color.
    pub(crate) fn material(&self, page: u8, color: &FontColor) -> Option<&Handle<UiColorMaterial>> {
        let position = FontColor::all().iter().position(|entry| entry == color)?;
        self.materials.get(usize::from(page))?.get(position)
    }

    /// Returns the sheet image of each page in page order.
    pub(crate) fn sheets(&self) -> &[Handle<Image>] {
        &self.sheets
    }
}

/// Returns the color that multiplies a white glyph to show a text color.
///
/// The values are the brightest colors of the palette rows of `usfont_a_h.tex`.
pub(crate) fn tint(color: &FontColor) -> Color {
    match color {
        FontColor::Normal => Color::srgb_u8(0x6A, 0x6A, 0x6A),
        FontColor::Blue => Color::srgb_u8(0x00, 0x62, 0xBD),
        FontColor::Red => Color::srgb_u8(0xBD, 0x00, 0x00),
        FontColor::Purple => Color::srgb_u8(0xE6, 0x00, 0xE6),
        FontColor::Green => Color::srgb_u8(0x5A, 0xE6, 0x7B),
        FontColor::Cyan => Color::srgb_u8(0x00, 0xE6, 0xE6),
        FontColor::Yellow => Color::srgb_u8(0xE6, 0xE6, 0x00),
        FontColor::White => Color::srgb_u8(0xE6, 0xE6, 0xE6),
    }
}

/// Returns the width in texels of every cell, from its left edge to its last glyph pixel.
fn measure(rgba: &[u8]) -> [u8; CELLS] {
    let mut widths = [EMPTY_CELL_WIDTH; CELLS];
    for (cell, width) in widths.iter_mut().enumerate() {
        let (left, top) = (cell % 16 * CELL, cell / 16 * CELL);
        let ink = (0..CELL)
            .rev()
            .find(|x| {
                (0..CELL).any(|y| {
                    let offset = ((top + y) * SHEET + left + x) * TEXEL + 3;
                    rgba.get(offset).is_some_and(|alpha| *alpha >= INK_ALPHA)
                })
            })
            .map(|x| x + 1);
        if let Some(ink) = ink {
            *width = ink as u8;
        }
    }
    widths
}
