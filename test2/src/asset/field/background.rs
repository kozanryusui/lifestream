//! Writes and reads the `background/` folder: `background.toml`, `tiles.tiles`,
//! and the texture pages of field section 8.
//!
//! | Key of `background.toml` | Value |
//! | --- | --- |
//! | `pixel_format` | Pixel format word of the section: 1 for paletted, 2 for direct-color backgrounds |
//! | `unused_mode` | Unused base layer word; written only when it differs from `pixel_format` |
//! | `base_present` | Base-layer presence flag; written only when `false` |
//! | `layer0` to `layer3` | Present layers: `width` and `height` in pixels; a missing table is an absent layer |
//! | `layer1.paletted_pages`, `refresh_pages`, `direct_pages`, `direct_transparent_pages` | Half-open texture page ranges `[start, end]`; the game reads only `refresh_pages` |
//! | `layer3.refresh_pages`, `direct_pages` | Half-open texture page ranges; the game reads only `refresh_pages` |
//! | `page[]` | Present texture pages: `slot` (0 to 41), `format`, `image`, and `big` |
//!
//! `refresh_pages` names the pages whose colors the game refreshes after a
//! palette write. `big` selects 32 by 32 pixel tiles instead of 16 by 16 and
//! is written only when `true`.
//!
//! # Page images
//!
//! A page is a 256 by 256 PNG in `pages/`:
//!
//! - Format 1 (paletted) pages are 8-bit grayscale; the gray value is the palette index.
//! - Format 2 (direct-color) pages are RGBA. Red, green, and blue hold the
//!   5-bit channels scaled to 8 bits; reading keeps the top 5 bits. Alpha
//!   holds the class of the raw word: 0 for the transparent word `0x0000`
//!   (color must be black), 255 for a color with bit 15 clear, and 127 for a
//!   color with bit 15 set. An opaque black pixel with bit 15 clear cannot
//!   exist, because its word is the transparent word.

use crate::asset::field::{palettes, tiles};
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, Context, Result};
use image::{GrayImage, ImageFormat, RgbaImage};
use lifestream_formats::common::image::{PixelData, PixelFormat};
use lifestream_formats::fld::{
    Background, BackgroundSection, Layer1, Layer2, Layer3, Texture, TextureEntry, Tile,
};
use std::fmt::Write;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use toml_edit::Table;

/// Width and height of a texture page, in pixels.
const PAGE_SIZE: u32 = 256;

/// Number of texture page slots.
const PAGE_SLOTS: usize = 42;

/// Alpha of a direct-color pixel with bit 15 set.
const ALPHA_BIT15: u8 = 127;

/// Files of the `background/` folder of a field.
pub struct BackgroundFiles {
    /// Text of `background.toml`.
    pub settings: String,
    /// Text of `tiles.tiles`.
    pub tiles: String,
    /// PNG files of the pages, by file name in `pages/`.
    pub pages: Vec<(String, Vec<u8>)>,
}

/// Returns the file name of the page in `slot`.
fn page_name(slot: usize) -> String {
    format!("page_{slot:02}.png")
}

/// Returns the PNG of a page.
fn encode_page(texture: &Texture) -> Result<Vec<u8>> {
    let data = texture.pixel_data.bytes();
    let mut png = Cursor::new(Vec::new());
    match texture.pixel_format {
        PixelFormat::Paletted => {
            let image = GrayImage::from_raw(PAGE_SIZE, PAGE_SIZE, data.to_vec())
                .context("a paletted page needs 256 by 256 indexes")?;
            image.write_to(&mut png, ImageFormat::Png)?;
        }
        PixelFormat::BGR555 => {
            let mut pixels = Vec::with_capacity(data.len() * 2);
            for word in data.chunks_exact(2) {
                let word = u16::from_le_bytes([word[0], word[1]]);
                // Scales a 5-bit channel to 8 bits so that the top 5 bits keep the value.
                let channel = |shift: u16| {
                    let value = ((word >> shift) & 31) as u8;
                    (value << 3) | (value >> 2)
                };
                let alpha = match (word, word & 0x8000 != 0) {
                    (0, _) => 0,
                    (_, true) => ALPHA_BIT15,
                    (_, false) => 255,
                };
                pixels.extend_from_slice(&[channel(0), channel(5), channel(10), alpha]);
            }
            let image = RgbaImage::from_raw(PAGE_SIZE, PAGE_SIZE, pixels)
                .context("a direct-color page needs 256 by 256 colors")?;
            image.write_to(&mut png, ImageFormat::Png)?;
        }
        _ => bail!("the PC game reads only paletted and direct-color pages"),
    }
    Ok(png.into_inner())
}

/// Returns the text of a page range key.
fn range(key: &str, start: u16, end: u16) -> String {
    format!("{key} = [{start}, {end}]\n")
}

/// Returns the files of the `background/` folder.
pub fn render(section: &BackgroundSection) -> Result<BackgroundFiles> {
    let mut out = String::from("schema_version = 1\n");
    let format = section.pixel_format as u16;
    let _ = writeln!(out, "pixel_format = {format}");
    if section.background.unused_mode != format {
        let _ = writeln!(out, "unused_mode = {}", section.background.unused_mode);
    }
    if !section.base_present {
        let _ = writeln!(out, "base_present = false");
    }
    let base = &section.background;
    let _ = write!(
        out,
        "\n[layer0]\nwidth = {}\nheight = {}\n",
        base.width, base.height
    );
    if let Some(layer) = &section.layer1 {
        let _ = write!(
            out,
            "\n[layer1]\nwidth = {}\nheight = {}\n",
            layer.width, layer.height
        );
        out.push_str(&range(
            "paletted_pages",
            layer.paletted_index_min,
            layer.paletted_index_max,
        ));
        out.push_str(&range(
            "refresh_pages",
            layer.paletted_transparent_index_min,
            layer.paletted_transparent_index_max,
        ));
        out.push_str(&range(
            "direct_pages",
            layer.direct_index_min,
            layer.direct_index_max,
        ));
        out.push_str(&range(
            "direct_transparent_pages",
            layer.direct_transparent_index_min,
            layer.direct_transparent_index_max,
        ));
    }
    if let Some(layer) = &section.layer2 {
        let _ = write!(
            out,
            "\n[layer2]\nwidth = {}\nheight = {}\n",
            layer.width, layer.height
        );
    }
    if let Some(layer) = &section.layer3 {
        let _ = write!(
            out,
            "\n[layer3]\nwidth = {}\nheight = {}\n",
            layer.width, layer.height
        );
        out.push_str(&range(
            "refresh_pages",
            layer.paletted_blending_index_min,
            layer.paletted_blending_index_max,
        ));
        out.push_str(&range(
            "direct_pages",
            layer.direct_blending_index_min,
            layer.direct_blending_index_max,
        ));
    }
    let mut pages = Vec::new();
    for (slot, entry) in section.textures.iter().enumerate() {
        let Some(texture) = &entry.texture else {
            continue;
        };
        let name = page_name(slot);
        let _ = writeln!(out, "\n[[page]]");
        let _ = writeln!(out, "slot = {slot}");
        let _ = writeln!(out, "format = {}", texture.pixel_format as u16);
        let _ = writeln!(out, "image = \"pages/{name}\"");
        if texture.big {
            let _ = writeln!(out, "big = true");
        }
        pages.push((name, encode_page(texture)?));
    }

    let mut text = tiles::header();
    let layers: [Option<&Vec<Tile>>; 4] = [
        Some(&section.background.tiles),
        section.layer1.as_ref().map(|layer| &layer.tiles),
        section.layer2.as_ref().map(|layer| &layer.tiles),
        section.layer3.as_ref().map(|layer| &layer.tiles),
    ];
    for (layer, list) in layers.iter().enumerate() {
        for tile in list.iter().flat_map(|list| list.iter()) {
            tiles::render_tile(&mut text, layer, tile);
        }
    }
    Ok(BackgroundFiles {
        settings: out,
        tiles: text,
        pages,
    })
}

/// Returns the texture of a page PNG, or an error message.
fn decode_page(bytes: &[u8], format: u16) -> Result<Texture, String> {
    let image = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|error| format!("the page image cannot be read: {error}"))?;
    if image.width() != PAGE_SIZE || image.height() != PAGE_SIZE {
        return Err("a page image needs 256 by 256 pixels".to_string());
    }
    let (pixel_format, data) = match format {
        1 => match image.as_luma8() {
            Some(gray) => (PixelFormat::Paletted, gray.as_raw().clone()),
            None => return Err("a paletted page needs an 8-bit grayscale image".to_string()),
        },
        2 => {
            let rgba = image.to_rgba8();
            let mut data = Vec::with_capacity(rgba.as_raw().len() / 2);
            for (index, pixel) in rgba.pixels().enumerate() {
                let [r, g, b, a] = pixel.0;
                let color =
                    u16::from(r >> 3) | (u16::from(g >> 3) << 5) | (u16::from(b >> 3) << 10);
                let word = match (a, color) {
                    (0, 0) => 0,
                    (0, _) => return Err(format!("pixel {index} has alpha 0 but is not black")),
                    (255, 0) => {
                        return Err(format!(
                            "pixel {index} is opaque black; use alpha 0 for the transparent word"
                        ))
                    }
                    (255, color) => color,
                    (ALPHA_BIT15, color) => color | 0x8000,
                    (alpha, _) => {
                        return Err(format!(
                            "pixel {index} has alpha {alpha}; use 0, 127, or 255"
                        ))
                    }
                };
                data.extend_from_slice(&word.to_le_bytes());
            }
            (PixelFormat::BGR555, data)
        }
        _ => return Err(format!("page format {format} is not 1 or 2")),
    };
    Ok(Texture {
        big: false,
        pixel_data: PixelData::from_vec(data, &pixel_format),
        pixel_format,
        width: PAGE_SIZE as usize,
        height: PAGE_SIZE as usize,
    })
}

/// Returns a page range key `[start, end]`.
fn read_range(reader: &mut Reader, table: &Table, key: &str) -> (u16, u16) {
    let [start, end] = reader.integers::<2>(table, key, 0, 0xffff);
    (start as u16, end as u16)
}

/// Returns the background section of the `background/` folder at `folder`.
///
/// Reads `background.toml`, `tiles.tiles`, `palettes.toml`, and the page images.
pub fn read(folder: &Path) -> Result<BackgroundSection, Vec<CheckedFile>> {
    let settings = load(folder, "background.toml").map_err(|file| vec![file])?;
    let tile_file = load(folder, "tiles.tiles").map_err(|file| vec![file])?;
    let palette_file = load(folder, "palettes.toml").map_err(|file| vec![file])?;
    let mut failed = Vec::new();

    let transparency_flags = match palettes::read(&palette_file) {
        Ok((_, flags)) => flags,
        Err(file) => {
            failed.push(file);
            Vec::new()
        }
    };

    let mut layers: [Vec<Tile>; 4] = Default::default();
    let mut tile_spans = Vec::new();
    let mut diagnostics = Vec::new();
    let mut offset = 0;
    let mut header = false;
    for line in tile_file.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let text = line.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        if !header {
            header = true;
            if text != tiles::HEADER {
                diagnostics.push(Diagnostic::error(
                    Code::Header,
                    span,
                    format!("the file needs the header `{}`", tiles::HEADER),
                ));
            }
            continue;
        }
        match tiles::read_tile(text, span.clone()) {
            Ok((layer, tile)) => {
                if layers.iter().skip(layer + 1).any(|later| !later.is_empty()) {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        span.clone(),
                        "tiles must be ordered by layer",
                    ));
                }
                if let Some(list) = layers.get_mut(layer) {
                    // Layer 0 draws from the primary page even with the alternate flag.
                    let page = match layer > 0 && tile.alternate_texture_page {
                        true => tile.texture_index2,
                        false => tile.texture_index,
                    };
                    tile_spans.push((page, span));
                    list.push(tile);
                }
            }
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    if !diagnostics.is_empty() {
        failed.push(CheckedFile {
            source: SourceFile::new(tile_file.path.clone(), tile_file.text.clone()),
            diagnostics,
        });
    }

    let document = match parse(&settings) {
        Ok(document) => document,
        Err(file) => {
            failed.push(file);
            return Err(failed);
        }
    };
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(
        root,
        &[
            "schema_version",
            "pixel_format",
            "unused_mode",
            "base_present",
            "layer0",
            "layer1",
            "layer2",
            "layer3",
            "page",
        ],
    );
    let format = reader.integer(root, "pixel_format", 1, 2) as u16;
    let base_present = reader.optional_bool(root, "base_present", true);
    let pixel_format = match format {
        2 => PixelFormat::BGR555,
        _ => PixelFormat::Paletted,
    };
    let [tiles0, tiles1, tiles2, tiles3] = layers;
    let size = |reader: &mut Reader, table: &Table| {
        (
            reader.integer(table, "width", 0, 0xffff) as u16,
            reader.integer(table, "height", 0, 0xffff) as u16,
        )
    };
    let (width, height) = match reader.optional_table(root, "layer0") {
        Some(table) => {
            reader.known_keys(table, &["width", "height"]);
            size(&mut reader, table)
        }
        None => {
            reader.error(None, root, "`background.toml` needs a `[layer0]` table");
            (0, 0)
        }
    };
    let background = Background {
        width,
        height,
        unused_mode: reader.optional_integer(root, "unused_mode", 0, 0xffff, i64::from(format))
            as u16,
        tiles: tiles0,
    };
    let check_absent = |reader: &mut Reader, present: bool, tiles: &Vec<Tile>, layer: usize| {
        if !present && !tiles.is_empty() {
            reader.error(
                None,
                root,
                format!("`tiles.tiles` has tiles of layer {layer}, but `background.toml` has no `[layer{layer}]`"),
            );
        }
    };
    let layer1 = reader.optional_table(root, "layer1").map(|table| {
        reader.known_keys(
            table,
            &[
                "width",
                "height",
                "paletted_pages",
                "refresh_pages",
                "direct_pages",
                "direct_transparent_pages",
            ],
        );
        let (width, height) = size(&mut reader, table);
        let paletted = read_range(&mut reader, table, "paletted_pages");
        let refresh = read_range(&mut reader, table, "refresh_pages");
        let direct = read_range(&mut reader, table, "direct_pages");
        let transparent = read_range(&mut reader, table, "direct_transparent_pages");
        Layer1 {
            width,
            height,
            paletted_index_min: paletted.0,
            paletted_index_max: paletted.1,
            paletted_transparent_index_min: refresh.0,
            paletted_transparent_index_max: refresh.1,
            direct_index_min: direct.0,
            direct_index_max: direct.1,
            direct_transparent_index_min: transparent.0,
            direct_transparent_index_max: transparent.1,
            tiles: Vec::new(),
        }
    });
    check_absent(&mut reader, layer1.is_some(), &tiles1, 1);
    let layer1 = layer1.map(|layer| Layer1 {
        tiles: tiles1,
        ..layer
    });
    let layer2 = reader.optional_table(root, "layer2").map(|table| {
        reader.known_keys(table, &["width", "height"]);
        let (width, height) = size(&mut reader, table);
        (width, height)
    });
    check_absent(&mut reader, layer2.is_some(), &tiles2, 2);
    let layer2 = layer2.map(|(width, height)| Layer2 {
        width,
        height,
        tiles: tiles2,
    });
    let layer3 = reader.optional_table(root, "layer3").map(|table| {
        reader.known_keys(table, &["width", "height", "refresh_pages", "direct_pages"]);
        let (width, height) = size(&mut reader, table);
        let refresh = read_range(&mut reader, table, "refresh_pages");
        let direct = read_range(&mut reader, table, "direct_pages");
        (width, height, refresh, direct)
    });
    check_absent(&mut reader, layer3.is_some(), &tiles3, 3);
    let layer3 = layer3.map(|(width, height, refresh, direct)| Layer3 {
        width,
        height,
        paletted_blending_index_min: refresh.0,
        paletted_blending_index_max: refresh.1,
        direct_blending_index_min: direct.0,
        direct_blending_index_max: direct.1,
        tiles: tiles3,
    });

    let mut textures: Vec<TextureEntry> = (0..PAGE_SLOTS)
        .map(|_| TextureEntry { texture: None })
        .collect();
    for table in reader.tables(root, "page") {
        reader.known_keys(table, &["slot", "format", "image", "big"]);
        let slot = reader.integer(table, "slot", 0, PAGE_SLOTS as i64 - 1) as usize;
        let format = reader.integer(table, "format", 1, 2) as u16;
        let big = reader.optional_bool(table, "big", false);
        let image = reader.string(table, "image");
        let path = folder.join(&image);
        let texture = match fs::read(&path) {
            Ok(bytes) => decode_page(&bytes, format),
            Err(error) => Err(format!("cannot read {}: {error}", path.display())),
        };
        match (texture, textures.get_mut(slot)) {
            (Ok(_), Some(entry)) if entry.texture.is_some() => {
                reader.error(
                    table.get("slot"),
                    table,
                    format!("slot {slot} has two pages"),
                );
            }
            (Ok(texture), Some(entry)) => entry.texture = Some(Texture { big, ..texture }),
            (Err(message), _) => reader.error(table.get("image"), table, message),
            (Ok(_), None) => {}
        }
    }
    if let Some(file) = reader.finish(&settings) {
        failed.push(file);
    }
    let missing: Vec<Diagnostic> = tile_spans
        .into_iter()
        .filter(|(page, _)| {
            textures
                .get(usize::from(*page))
                .is_none_or(|entry| entry.texture.is_none())
        })
        .map(|(page, span)| {
            Diagnostic::error(
                Code::Range,
                span,
                format!("the tile draws from page {page}, which `background.toml` does not define"),
            )
        })
        .collect();
    if !missing.is_empty() {
        failed.push(CheckedFile {
            source: SourceFile::new(tile_file.path.clone(), tile_file.text.clone()),
            diagnostics: missing,
        });
    }
    if !failed.is_empty() {
        return Err(failed);
    }
    Ok(BackgroundSection {
        pixel_format,
        base_present,
        transparency_flags,
        background,
        layer1,
        layer2,
        layer3,
        textures,
    })
}
