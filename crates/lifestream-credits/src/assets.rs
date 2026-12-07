//! Loads the credit lines, the fonts and the caption of `cr_us.lgp`.
//!
//! Each line gets the pen start that centres it in the credit view, as the
//! original computes after loading `people.bin`. Font textures turn into one
//! image per CLUT row that a line uses. Glyph
//! positions, sizes and advances are logical frame pixels: half the hi-res
//! pixels of the original 640 × 480 screen.

use lifestream_app::vfs::VFS;
use lifestream_render::model::texture::image_from_tex_palette;

use anyhow::{Context as ContextExt, Result};
use bevy::{image::ImageSampler, prelude::*};
use lifestream_formats::{
    credits::{CreditGlyph, CreditLine, CreditLineStyle, CreditLines},
    TEX,
};
use lifestream_vfs::Language;
use std::collections::HashMap;

/// Glyph advances in hi-res pixels, indexed by atlas cell.
///
/// The small styles advance by half the value.
const ADVANCES: [u8; 48] = [
    30, 26, 27, 28, 25, 24, 29, 27, 11, 17, 28, 22, 32, 27, 32, 28, //
    32, 27, 26, 26, 28, 29, 32, 30, 29, 28, 16, 21, 10, 10, 10, 30, //
    14, 15, 10, 19, 20, 18, 22, 32, 30, 30, 32, 32, 25, 25, 26, 32,
];
/// Atlas columns of every font region.
const ATLAS_COLUMNS: u8 = 8;
/// Large glyph cell in texture pixels; `0.125` and `0.15625` of a 256-pixel texture.
const LARGE_CELL: Vec2 = Vec2::new(32.0, 40.0);
/// Small glyph cell in texture pixels; `0.0625` and `0.078125` of a 256-pixel texture.
const SMALL_CELL: Vec2 = Vec2::new(16.0, 20.0);
/// Offset of the second quarter of `font_s.tim` in texture pixels; `0.5` of 256.
const SMALL_QUARTER: f32 = 128.0;
/// Credit view width in hi-res pixels.
const VIEW_WIDTH: i32 = 640;
/// Logical frame pixels per hi-res pixel.
pub(crate) const HI_RES_SCALE: f32 = 0.5;

/// Names a font texture of the credits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FontTexture {
    /// `font.tim`.
    Font,
    /// `font_ub.tim`.
    FontUb,
    /// `font_ua.tim`.
    FontUa,
    /// `font_s.tim`.
    Small,
}

impl FontTexture {
    /// Returns the texture of a line style.
    fn of(style: &CreditLineStyle) -> Self {
        match style {
            CreditLineStyle::Font => Self::Font,
            CreditLineStyle::FontUb => Self::FontUb,
            CreditLineStyle::FontUa => Self::FontUa,
            CreditLineStyle::SmallTopLeft
            | CreditLineStyle::SmallBottomLeft
            | CreditLineStyle::SmallTopRight => Self::Small,
        }
    }

    /// Returns the VFS path of the texture.
    fn path(&self) -> &'static str {
        match self {
            Self::Font => "ff7/data/cd/font.tex",
            Self::FontUb => "ff7/data/cd/font_ub.tex",
            Self::FontUa => "ff7/data/cd/font_ua.tex",
            Self::Small => "ff7/data/cd/font_s.tex",
        }
    }
}

/// Texture region and placement of a drawn glyph.
pub(crate) struct GlyphCell {
    /// Source rectangle in texture pixels, Y down.
    pub rect: Rect,
    /// Drawn size in logical frame pixels.
    pub size: Vec2,
    /// Pen advance in logical frame pixels.
    pub advance: f32,
}

/// Holds the end of the credits for a language.
pub(crate) struct CreditsLayout {
    /// Lines that scroll before the wipe starts.
    pub scrolled_lines: usize,
    /// Caption quads as screen rectangle and texture rectangle, in hi-res pixels
    /// and texture pixels. Two texture rows stand side by side.
    pub caption: &'static [(Rect, Rect)],
}

impl CreditsLayout {
    /// Returns the layout of `language`.
    fn of(language: &Language) -> &'static Self {
        match language {
            Language::En | Language::Ja => &ENGLISH,
            Language::Fr => &FRENCH,
            Language::De => &GERMAN,
            Language::Es => &SPANISH,
        }
    }
}

/// Returns a caption quad at `x` of the first or second texture row, `width` pixels wide.
const fn caption_quad(x: f32, width: f32, row: f32) -> (Rect, Rect) {
    (
        Rect {
            min: Vec2::new(x, 224.0),
            max: Vec2::new(x + width, 256.0),
        },
        Rect {
            min: Vec2::new(0.0, 32.0 * row),
            max: Vec2::new(width, 32.0 * (row + 1.0)),
        },
    )
}

/// English end of the credits.
static ENGLISH: CreditsLayout = CreditsLayout {
    scrolled_lines: 0x210,
    caption: &[
        caption_quad(131.0, 200.0, 0.0),
        caption_quad(324.0, 187.0, 1.0),
    ],
};

/// French end of the credits.
static FRENCH: CreditsLayout = CreditsLayout {
    scrolled_lines: 0x21b,
    caption: &[
        caption_quad(136.0, 210.0, 0.0),
        caption_quad(339.0, 187.0, 1.0),
    ],
};

/// German end of the credits, whose caption fits a single texture row.
static GERMAN: CreditsLayout = CreditsLayout {
    scrolled_lines: 0x214,
    caption: &[caption_quad(192.0, 256.0, 0.0)],
};

/// Spanish end of the credits.
static SPANISH: CreditsLayout = CreditsLayout {
    scrolled_lines: 0x213,
    caption: &[
        caption_quad(116.0, 220.0, 0.0),
        caption_quad(339.0, 187.0, 1.0),
    ],
};

/// Credit lines, font images and caption image of the credits scene.
#[derive(Resource)]
pub(crate) struct CreditsAssets {
    /// Lines in scroll order.
    pub lines: Vec<CreditLine>,
    /// Font image of every texture and CLUT row that a line uses.
    fonts: HashMap<(FontTexture, u8), Handle<Image>>,
    /// `after_1.tim` with CLUT row 0: "Five hundred years later..." in the language.
    pub caption: Handle<Image>,
    /// End of the credits for the language of the loaded files.
    pub layout: &'static CreditsLayout,
}

impl CreditsAssets {
    /// Loads the lines, the font images the lines use and the caption.
    pub fn load(vfs: &VFS, images: &mut Assets<Image>) -> Result<Self> {
        let mut lines = vfs
            .get_parsed::<CreditLines>("ff7/data/cd/people.bin")
            .context("credit lines")?
            .lines;
        for line in &mut lines {
            line.x = centered_x(line);
        }
        let mut textures: HashMap<FontTexture, TEX> = HashMap::new();
        let mut fonts = HashMap::new();
        for line in &lines {
            let texture = FontTexture::of(&line.style);
            let key = (texture, line.clut);
            if fonts.contains_key(&key) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(e) = textures.entry(texture) {
                let tex = vfs
                    .get_parsed::<TEX>(texture.path())
                    .with_context(|| texture.path())?;
                e.insert(tex);
            }
            let Some(tex) = textures.get(&texture) else {
                continue;
            };
            let image = pixel_image(tex, line.clut).with_context(|| texture.path())?;
            fonts.insert(key, images.add(image));
        }
        let caption_tex = vfs
            .get_parsed::<TEX>("ff7/data/cd/after_1.tex")
            .context("caption")?;
        let caption = images.add(pixel_image(&caption_tex, 0).context("caption")?);
        Ok(Self {
            lines,
            fonts,
            caption,
            layout: CreditsLayout::of(&vfs.vfs.language),
        })
    }

    /// Returns the font image of a line.
    pub fn font(&self, line: &CreditLine) -> Option<Handle<Image>> {
        self.fonts
            .get(&(FontTexture::of(&line.style), line.clut))
            .cloned()
    }
}

/// Returns the texture region, size and advance of atlas cell `cell` in `style`.
pub(crate) fn glyph(style: &CreditLineStyle, cell: u8) -> GlyphCell {
    let column = f32::from(cell % ATLAS_COLUMNS);
    let row = f32::from(cell / ATLAS_COLUMNS);
    let (cell_size, origin) = match style {
        CreditLineStyle::Font | CreditLineStyle::FontUb | CreditLineStyle::FontUa => {
            (LARGE_CELL, Vec2::ZERO)
        }
        CreditLineStyle::SmallTopLeft => (SMALL_CELL, Vec2::ZERO),
        CreditLineStyle::SmallBottomLeft => (SMALL_CELL, Vec2::new(0.0, SMALL_QUARTER)),
        CreditLineStyle::SmallTopRight => (SMALL_CELL, Vec2::new(SMALL_QUARTER, 0.0)),
    };
    let min = origin + Vec2::new(column, row) * cell_size;
    GlyphCell {
        rect: Rect::from_corners(min, min + cell_size),
        // Texture pixels and hi-res pixels match one to one.
        size: cell_size * HI_RES_SCALE,
        advance: f32::from(advance(style, cell)) * HI_RES_SCALE,
    }
}

/// Returns the advance of atlas cell `cell` in `style` in hi-res pixels.
///
/// The small styles halve the table value with an integer shift, so odd
/// values lose half a pixel.
fn advance(style: &CreditLineStyle, cell: u8) -> u8 {
    let advance = ADVANCES.get(usize::from(cell)).copied().unwrap_or(0);
    match style {
        CreditLineStyle::Font | CreditLineStyle::FontUb | CreditLineStyle::FontUa => advance,
        CreditLineStyle::SmallTopLeft
        | CreditLineStyle::SmallBottomLeft
        | CreditLineStyle::SmallTopRight => advance >> 1,
    }
}

/// Returns the pen start in hi-res pixels that centres `line` in the credit view.
///
/// A line with the centre control counts as wide as the view and starts at
/// the left edge; its second column starts at the centre.
fn centered_x(line: &CreditLine) -> i32 {
    let mut width = 0;
    for step in &line.glyphs {
        match step {
            CreditGlyph::Cell(cell) => width += i32::from(advance(&line.style, *cell)),
            // The width becomes the view width: `(640 - 640) >> 1 = 0`.
            CreditGlyph::Center => return 0,
        }
    }
    (VIEW_WIDTH - width) >> 1
}

/// Builds a palette image with nearest sampling, so atlas neighbours do not
/// bleed into a glyph.
fn pixel_image(tex: &TEX, palette: u8) -> Result<Image> {
    let mut image = image_from_tex_palette(tex, usize::from(palette))?;
    image.sampler = ImageSampler::nearest();
    Ok(image)
}
