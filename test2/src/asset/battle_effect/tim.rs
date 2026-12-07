//! Writes and reads TIM textures: a `<name>.tim.toml` with the palette and origins, and a `<name>.tim.png` with the palette indexes.
//!
//! | Key | Value |
//! | --- | --- |
//! | `depth` | Bits per pixel: 4 or 8 |
//! | `palette_origin` | Framebuffer position `[x, y]` of the palette, X in 16-bit words |
//! | `palette_width` | Colors per palette row |
//! | `palette` | BGR555 color words, row after row; bit 15 is the semitransparency bit |
//! | `image_origin` | Framebuffer position `[x, y]` of the image, X in 16-bit words |
//! | `empty_image_rows` | Rows of an image without pixels; the texture then has no PNG |
//!
//! The PNG is 8-bit grayscale: the gray value is the palette index. Four-bit
//! images pack four pixels per 16-bit word, low nibble first; eight-bit
//! images pack two. The flags word, the block lengths, and the block sizes
//! derive from the source.

use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use image::{GrayImage, ImageFormat};
use lifestream_formats::{TimBlock, TimFile};
use std::fmt::Write;
use std::io::Cursor;

/// Palette colors per line of the palette list.
const COLORS_PER_LINE: usize = 16;

/// Returns the pixels per 16-bit word of a depth.
fn pixels_per_word(depth: u32) -> Option<u32> {
    match depth {
        4 => Some(4),
        8 => Some(2),
        _ => None,
    }
}

/// Returns the settings text and the PNG of a texture; no PNG for an image without pixels.
///
/// Fails when the flags word has bits that the source does not hold.
pub fn render(texture: &TimFile) -> Result<(String, Option<Vec<u8>>)> {
    let depth = match texture.flags & 3 {
        0 => 4,
        1 => 8,
        _ => bail!("the TIM is not a 4-bit or 8-bit indexed texture"),
    };
    let palette = texture.palette.as_ref().context("the TIM has no palette")?;
    ensure!(
        texture.flags == (depth / 8) | 8,
        "the TIM flags word has bits that the source does not hold"
    );
    let mut out = String::from("schema_version = 1\n");
    let _ = writeln!(out, "depth = {depth}");
    let _ = writeln!(out, "palette_origin = [{}, {}]", palette.x, palette.y);
    let _ = writeln!(out, "palette_width = {}", palette.width);
    let words: Vec<String> = palette
        .data
        .chunks_exact(2)
        .filter_map(|pair| <[u8; 2]>::try_from(pair).ok())
        .map(|pair| format!("{:#06x}", u16::from_le_bytes(pair)))
        .collect();
    let _ = writeln!(out, "palette = [");
    for line in words.chunks(COLORS_PER_LINE) {
        let _ = writeln!(out, "    {},", line.join(", "));
    }
    let _ = writeln!(out, "]");
    let image = &texture.image;
    let _ = writeln!(out, "image_origin = [{}, {}]", image.x, image.y);
    if image.width == 0 {
        let _ = writeln!(out, "empty_image_rows = {}", image.height);
        return Ok((out, None));
    }
    let pixels: Vec<u8> = match depth {
        4 => image
            .data
            .iter()
            .flat_map(|byte| [byte & 0x0f, byte >> 4])
            .collect(),
        _ => image.data.clone(),
    };
    let width = u32::from(image.width) * pixels_per_word(depth).unwrap_or(2);
    let gray = GrayImage::from_raw(width, u32::from(image.height), pixels)
        .context("the TIM pixels do not fill the image")?;
    let mut png = Cursor::new(Vec::new());
    gray.write_to(&mut png, ImageFormat::Png)?;
    Ok((out, Some(png.into_inner())))
}

/// Returns the texture of a settings file and its PNG bytes, if the image has pixels.
pub fn read(source: &SourceFile, png: Option<&[u8]>) -> Result<TimFile, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(
        root,
        &[
            "schema_version",
            "depth",
            "palette_origin",
            "palette_width",
            "palette",
            "image_origin",
            "empty_image_rows",
        ],
    );
    let depth = reader.integer(root, "depth", 4, 8) as u32;
    let per_word = match pixels_per_word(depth) {
        Some(per_word) => per_word,
        None => {
            reader.error(root.get("depth"), root, "`depth` is 4 or 8");
            4
        }
    };
    let short = i64::from(u16::MAX);
    let [palette_x, palette_y] = reader
        .integers::<2>(root, "palette_origin", 0, short)
        .map(|value| value as u16);
    let palette_width = reader.integer(root, "palette_width", 1, short) as u16;
    let colors: Vec<u16> = reader
        .optional_list(root, "palette", 0, short)
        .unwrap_or_default()
        .into_iter()
        .map(|value| value as u16)
        .collect();
    if colors.is_empty() || !colors.len().is_multiple_of(usize::from(palette_width)) {
        reader.error(
            root.get("palette"),
            root,
            "the palette needs whole rows of `palette_width` colors",
        );
    }
    let [image_x, image_y] = reader
        .integers::<2>(root, "image_origin", 0, short)
        .map(|value| value as u16);
    let image = match (png, root.contains_key("empty_image_rows")) {
        (None, true) => Some(TimBlock {
            x: image_x,
            y: image_y,
            width: 0,
            height: reader.integer(root, "empty_image_rows", 0, short) as u16,
            data: Vec::new(),
        }),
        (Some(png), false) => match image::load_from_memory_with_format(png, ImageFormat::Png) {
            Ok(image) => match image.as_luma8() {
                Some(gray) => {
                    let (width, height) = gray.dimensions();
                    if width % per_word != 0 {
                        reader.error(
                            None,
                            root,
                            format!("the image width needs a multiple of {per_word} pixels"),
                        );
                    }
                    let limit = 1u8 << depth.min(7);
                    if depth == 4 && gray.as_raw().iter().any(|index| *index >= limit) {
                        reader.error(None, root, "a 4-bit image uses indexes 0 to 15");
                    }
                    let data: Vec<u8> = match depth {
                        4 => gray
                            .as_raw()
                            .chunks_exact(2)
                            .map(|pair| {
                                let low = pair.first().copied().unwrap_or(0);
                                let high = pair.get(1).copied().unwrap_or(0);
                                low | high << 4
                            })
                            .collect(),
                        _ => gray.as_raw().clone(),
                    };
                    Some(TimBlock {
                        x: image_x,
                        y: image_y,
                        width: (width / per_word) as u16,
                        height: height as u16,
                        data,
                    })
                }
                None => {
                    reader.error(None, root, "the TIM image needs 8-bit grayscale indexes");
                    None
                }
            },
            Err(error) => {
                reader.error(None, root, format!("the TIM image cannot be read: {error}"));
                None
            }
        },
        _ => {
            reader.error(
                None,
                root,
                "a TIM needs a PNG, or `empty_image_rows` without a PNG",
            );
            None
        }
    };
    let palette = TimBlock {
        x: palette_x,
        y: palette_y,
        width: palette_width,
        height: (colors.len() / usize::from(palette_width.max(1))) as u16,
        data: colors
            .iter()
            .flat_map(|color| color.to_le_bytes())
            .collect(),
    };
    match (reader.finish(source), image) {
        (None, Some(image)) => Ok(TimFile {
            flags: (depth / 8) | 8,
            palette: Some(palette),
            image,
        }),
        (Some(file), _) => Err(file),
        (None, None) => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: Vec::new(),
        }),
    }
}
