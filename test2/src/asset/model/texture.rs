//! Writes and reads textures: a `<name>.toml` with the header settings and
//! the raw palette, and a `<name>.png` with the palette indexes.
//!
//! | Key | Value |
//! | --- | --- |
//! | `storage` | `"indexed"` (default), `"bgr555"` for 16-bit direct colors, or `"legacy"` for the shifted layout of two battle textures that the game rejects |
//! | `palette` | Raw palette colors as `0xAARRGGBB` words, row after row |
//! | `palette_rows` | Declared palette rows; can exceed the stored rows |
//! | `colors_per_row` | Colors in each row: 16 or 256 |
//! | `color_key` | Whether palette index 0 is transparent |
//! | `clut_origin`, `image_origin` | Source VRAM origins `[x, y]` of the palette and the image |
//! | `texture_page` | Source texture page; default: derived from the image origin |
//! | `alpha_fe` | Whether the palette has alpha `0xFE` colors; default: derived from the palette |
//! | `output_format_control` | Output format selection; default 0 |
//! | `bits_per_color` | Allowed bits per color channel `[min, max]`; default `[4, 8]` |
//! | `max_alpha_bits` | Default 8 |
//! | `bits_per_pixel` | Allowed bits per pixel `[min, max]`; default `[8, 32]` |
//! | `replacement_alpha` | Alpha that replaces source alpha `0xFE`; default 255 |
//! | `render_mode` | Default 4 |
//! | `active_palette_row` | Default 0 |
//! | `palette_<flag>` | A boolean per bit of the palette allocation flags: `palette_extra_copy_0`, `palette_extra_copy_1`, `palette_unknown_<n>` |
//! | `upload_<flag>` | A boolean per bit of the upload flags: `upload_keep_pure_black`, `upload_flip_rows`, `upload_unknown_<n>` |
//! | `saved_palette_address`, `saved_pixel_address` | Legacy storage only: the stored address words |
//!
//! The PNG is 8-bit grayscale: the gray value is the palette index. The
//! compiler derives the other header words: the source depth (4 for 16
//! colors, 8 for 256), the texture page from the image origin unless
//! `texture_page` sets it (battle textures store pages 3 and 5), the alpha
//! `0xFE` flag and minimum alpha bits from the palette unless `alpha_fe` sets
//! the flag (five battle textures clear it), and the counts. The
//! two memory addresses that the exporter saved compile to 0; the game
//! replaces them at load.
//!
//! BGR555 textures have no palette keys. Their PNG is RGBA: each 5-bit
//! channel `c` is stored as `c << 3`, and bit 15 as alpha 255 (set) or 0.
//! Legacy textures lack the palette flags word at `0x2c`, so the later header
//! words are four bytes earlier. The game rejects them; their source keeps
//! the stored address words, because no proof allows changing them.

use crate::asset::named::Bits;
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use image::{GrayImage, ImageFormat, RgbaImage};
use lifestream_formats::common::image::{Color, PixelFormat};
use lifestream_formats::{Parsable, TextureFile};
use std::fmt::Write;
use std::io::Cursor;

/// Byte offset of the saved palette address in the header.
pub const PALETTE_ADDRESS: usize = 0x60;

/// Byte offset of the saved pixel address in the header.
pub const PIXEL_ADDRESS: usize = 0xD4;

/// Byte offset of the palette flags word that legacy textures lack.
const LEGACY_GAP: usize = 0x2c;

/// Palette allocation flags; bits 0 and 1 request extra palette copies in memory.
const PALETTE_FLAGS: Bits = Bits {
    names: &["extra_copy_0", "extra_copy_1"],
    width: 32,
};

/// Key prefix of the palette allocation flags.
const PALETTE_PREFIX: &str = "palette_";

/// Upload flags; the game tests bits 0 to 7 together: any set bit keeps pure black.
const UPLOAD_FLAGS: Bits = Bits {
    names: &["keep_pure_black", "", "", "", "", "", "", "", "flip_rows"],
    width: 32,
};

/// Key prefix of the upload flags.
const UPLOAD_PREFIX: &str = "upload_";

/// Channel layout words of BGR555 storage: bits, masks, shifts, scaled bits, and maxima.
const BGR555_LAYOUT: [u32; 20] = [
    5, 5, 5, 1, 0x1f, 0x3e0, 0x7c00, 0x8000, 0, 5, 10, 15, 3, 3, 3, 7, 0x1f, 0x1f, 0x1f, 1,
];

/// Pixel storage of a texture.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Storage {
    /// Byte palette indexes with a palette.
    Indexed,
    /// 16-bit BGR555 colors without a palette.
    Bgr555,
    /// Byte palette indexes in the shifted layout without the palette flags word.
    Legacy {
        /// Stored palette and pixel address words.
        addresses: [u32; 2],
    },
}

/// Colors per line of the palette list.
const COLORS_PER_LINE: usize = 8;

/// Returns the source depth of a row length.
fn source_depth(colors_per_row: u32) -> Option<u32> {
    match colors_per_row {
        16 => Some(4),
        256 => Some(8),
        _ => None,
    }
}

/// Returns the source texture page of an image origin and source depth.
fn texture_page(origin: [u32; 2], depth: u32) -> u32 {
    let [x, y] = origin;
    match depth {
        4 => x / 64 + 16 * (y / 256),
        8 => x / 128 + 8 * (y / 256),
        _ => x / 256 + 4 * (y / 256),
    }
}

/// Returns whether the palette has a nonblack color with alpha `0xFE`.
fn has_alpha_fe(palette: &[Color]) -> bool {
    palette
        .iter()
        .any(|color| color.a == 0xFE && (color.r, color.g, color.b) != (0, 0, 0))
}

/// Returns the texture that the settings and indexes describe, with the derived words.
fn build(settings: Settings, width: u32, height: u32, pixels: Vec<u8>) -> Result<TextureFile> {
    let direct = settings.storage == Storage::Bgr555;
    let depth = match direct {
        true => 16,
        false => source_depth(settings.colors_per_row)
            .context("a texture needs 16 or 256 colors per row")?,
    };
    let addresses = match settings.storage {
        Storage::Legacy { addresses } => addresses,
        _ => [0, 0],
    };
    let alpha_fe = settings
        .alpha_fe
        .unwrap_or_else(|| has_alpha_fe(&settings.palette));
    Ok(TextureFile {
        version: 1,
        output_format_control: settings.output_format_control,
        color_key: u32::from(settings.color_key),
        has_alpha_fe: u32::from(alpha_fe),
        texture_page: settings
            .texture_page
            .unwrap_or_else(|| texture_page(settings.image_origin, depth)),
        bits_per_color: settings.bits_per_color,
        alpha_bits: [4 * u32::from(alpha_fe), settings.max_alpha_bits],
        bits_per_pixel_range: settings.bits_per_pixel,
        palette_flags: settings.palette_flags,
        palette_rows: settings.palette_rows,
        colors_per_row: settings.colors_per_row,
        source_depth: depth,
        width,
        height,
        pitch: 0,
        unused_0x48: 0,
        has_palette: u32::from(!direct),
        index_bits: if direct { 0 } else { 8 },
        indexed_format: 0,
        stored_colors: u32::try_from(settings.palette.len())?,
        colors_per_row_copy: settings.colors_per_row,
        palette_address: addresses[0],
        bits_per_pixel: if direct { 16 } else { 8 },
        pixel_format: if direct {
            PixelFormat::BGR555
        } else {
            PixelFormat::Paletted
        },
        channel_layout: if direct { BGR555_LAYOUT } else { [0; 20] },
        has_key_table: 0,
        key_table_address: 0,
        replacement_alpha: settings.replacement_alpha,
        render_mode: settings.render_mode,
        upload_flags: settings.upload_flags,
        active_palette_row: settings.active_palette_row,
        pixel_address: addresses[1],
        upload_address: 0,
        clut_origin: settings.clut_origin,
        image_origin: settings.image_origin,
        extension: None,
        palette: settings.palette,
        pixels,
        key_table: Vec::new(),
        trailing: Vec::new(),
    })
}

/// Settings of `<name>.toml`.
struct Settings {
    /// Pixel storage.
    storage: Storage,
    /// Raw palette colors.
    palette: Vec<Color>,
    /// Declared palette rows.
    palette_rows: u32,
    colors_per_row: u32,
    /// Index-zero color key.
    color_key: bool,
    /// Palette VRAM origin.
    clut_origin: [u32; 2],
    /// Image VRAM origin.
    image_origin: [u32; 2],
    /// Texture page; `None` derives it from the image origin.
    texture_page: Option<u32>,
    /// Alpha `0xFE` flag; `None` derives it from the palette.
    alpha_fe: Option<bool>,
    /// Output format selection.
    output_format_control: u32,
    /// Allowed bits per color channel.
    bits_per_color: [u32; 2],
    /// Maximum alpha bits.
    max_alpha_bits: u32,
    /// Allowed bits per pixel.
    bits_per_pixel: [u32; 2],
    /// Palette allocation flags.
    palette_flags: u32,
    /// Replacement alpha for source alpha `0xFE`.
    replacement_alpha: i32,
    render_mode: u32,
    upload_flags: u32,
    active_palette_row: u32,
}

/// Returns the texture of legacy bytes in the ordinary layout, or `None` when the bytes are not a legacy texture.
fn legacy(bytes: &[u8]) -> Option<TextureFile> {
    let mut ordinary = bytes.get(..LEGACY_GAP)?.to_vec();
    ordinary.extend_from_slice(&[0; 4]);
    ordinary.extend_from_slice(bytes.get(LEGACY_GAP..)?);
    TextureFile::from_bytes(&ordinary)
        .ok()
        .filter(|texture| texture.trailing.is_empty() && texture.height > 0)
}

/// Returns the native bytes of a texture in its storage.
fn native_bytes(texture: &TextureFile, storage: &Storage) -> Result<Vec<u8>> {
    let mut bytes = texture.to_bytes()?;
    if matches!(storage, Storage::Legacy { .. }) {
        ensure!(
            texture.palette_flags == 0,
            "a legacy texture has no palette flags"
        );
        bytes.drain(LEGACY_GAP..LEGACY_GAP + 4);
    }
    Ok(bytes)
}

/// Returns the settings text and the PNG of the native bytes of a texture.
///
/// Fails when the texture does not follow the texture rules, because the
/// source files could not rebuild it.
pub fn render(bytes: &[u8]) -> Result<(String, Vec<u8>)> {
    let parsed = TextureFile::from_bytes(bytes)?;
    let (texture, storage) = match legacy(bytes) {
        Some(texture) if !parsed.trailing.is_empty() => {
            let addresses = [texture.palette_address, texture.pixel_address];
            (texture, Storage::Legacy { addresses })
        }
        _ if parsed.has_palette == 0 && parsed.pixel_format == PixelFormat::BGR555 => {
            (parsed, Storage::Bgr555)
        }
        _ => (parsed, Storage::Indexed),
    };
    ensure!(texture.version == 1, "the texture version is not 1");
    ensure!(
        storage == Storage::Bgr555
            || (texture.has_palette == 1 && texture.pixel_format == PixelFormat::Paletted),
        "the texture is not a byte-indexed paletted texture"
    );
    let depth = match storage {
        Storage::Bgr555 => Some(16),
        _ => source_depth(texture.colors_per_row),
    };
    let settings = Settings {
        storage: storage.clone(),
        palette: texture.palette.clone(),
        palette_rows: texture.palette_rows,
        colors_per_row: texture.colors_per_row,
        color_key: texture.color_key != 0,
        clut_origin: texture.clut_origin,
        image_origin: texture.image_origin,
        texture_page: depth
            .map(|depth| texture_page(texture.image_origin, depth))
            .filter(|derived| *derived == texture.texture_page)
            .map_or(Some(texture.texture_page), |_| None),
        alpha_fe: (has_alpha_fe(&texture.palette) != (texture.has_alpha_fe != 0))
            .then_some(texture.has_alpha_fe != 0),
        output_format_control: texture.output_format_control,
        bits_per_color: texture.bits_per_color,
        max_alpha_bits: texture.alpha_bits[1],
        bits_per_pixel: texture.bits_per_pixel_range,
        palette_flags: texture.palette_flags,
        replacement_alpha: texture.replacement_alpha,
        render_mode: texture.render_mode,
        upload_flags: texture.upload_flags,
        active_palette_row: texture.active_palette_row,
    };
    if texture.color_key > 1 {
        bail!("the color key word is not 0 or 1");
    }
    let texture_page_key = settings.texture_page;
    let alpha_fe_key = settings.alpha_fe;
    let expected = build(
        settings,
        texture.width,
        texture.height,
        texture.pixels.clone(),
    )?;
    let mut stock = bytes.to_vec();
    let mut derived = native_bytes(&expected, &storage)?;
    if !matches!(storage, Storage::Legacy { .. }) {
        for offset in [PALETTE_ADDRESS, PIXEL_ADDRESS] {
            for bytes in [&mut stock, &mut derived] {
                if let Some(word) = bytes.get_mut(offset..offset + 4) {
                    word.fill(0);
                }
            }
        }
    }
    if let Some(offset) = stock.iter().zip(&derived).position(|(a, b)| a != b) {
        bail!("the texture header does not follow the derivation rules at byte {offset:#x}");
    }
    ensure!(
        stock.len() == derived.len(),
        "the texture has bytes that the source does not describe"
    );

    let mut out = String::from("schema_version = 1\n");
    match &storage {
        Storage::Indexed => {}
        Storage::Bgr555 => {
            let _ = writeln!(out, "storage = \"bgr555\"");
        }
        Storage::Legacy { addresses } => {
            let _ = writeln!(out, "storage = \"legacy\"");
            let _ = writeln!(out, "saved_palette_address = {:#010x}", addresses[0]);
            let _ = writeln!(out, "saved_pixel_address = {:#010x}", addresses[1]);
        }
    }
    if storage != Storage::Bgr555 {
        let _ = writeln!(out, "palette_rows = {}", expected.palette_rows);
        let _ = writeln!(out, "colors_per_row = {}", expected.colors_per_row);
    }
    let _ = writeln!(out, "color_key = {}", expected.color_key != 0);
    let [x, y] = expected.clut_origin;
    let _ = writeln!(out, "clut_origin = [{x}, {y}]");
    let [x, y] = expected.image_origin;
    let _ = writeln!(out, "image_origin = [{x}, {y}]");
    if let Some(page) = texture_page_key {
        let _ = writeln!(out, "texture_page = {page}");
    }
    if let Some(flag) = alpha_fe_key {
        let _ = writeln!(out, "alpha_fe = {flag}");
    }
    let mut optional = |key: &str, value: String, default: &str| {
        if value != default {
            let _ = writeln!(out, "{key} = {value}");
        }
    };
    optional(
        "output_format_control",
        expected.output_format_control.to_string(),
        "0",
    );
    let pair = |values: [u32; 2]| format!("[{}, {}]", values[0], values[1]);
    optional("bits_per_color", pair(expected.bits_per_color), "[4, 8]");
    optional("max_alpha_bits", expected.alpha_bits[1].to_string(), "8");
    optional(
        "bits_per_pixel",
        pair(expected.bits_per_pixel_range),
        "[8, 32]",
    );
    optional(
        "replacement_alpha",
        expected.replacement_alpha.to_string(),
        "255",
    );
    optional("render_mode", expected.render_mode.to_string(), "4");
    optional(
        "active_palette_row",
        expected.active_palette_row.to_string(),
        "0",
    );
    PALETTE_FLAGS.write(&mut out, PALETTE_PREFIX, expected.palette_flags);
    UPLOAD_FLAGS.write(&mut out, UPLOAD_PREFIX, expected.upload_flags);
    if storage == Storage::Bgr555 {
        // Each 5-bit channel becomes `c << 3`; bit 15 becomes alpha 255 or 0.
        let mut rgba = Vec::with_capacity(expected.pixels.len() * 2);
        for pair in expected.pixels.chunks_exact(2) {
            let word = pair
                .first()
                .zip(pair.get(1))
                .map_or(0, |(low, high)| u16::from_le_bytes([*low, *high]));
            let channel = |shift: u16| ((word >> shift) & 0x1f) as u8 * 8;
            let alpha = if word & 0x8000 != 0 { 255 } else { 0 };
            rgba.extend_from_slice(&[channel(0), channel(5), channel(10), alpha]);
        }
        let image = RgbaImage::from_raw(expected.width, expected.height, rgba)
            .context("the texture pixels do not fill its dimensions")?;
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, ImageFormat::Png)?;
        return Ok((out, png.into_inner()));
    }
    let _ = writeln!(out, "palette = [");
    for line in expected.palette.chunks(COLORS_PER_LINE) {
        let words: Vec<String> = line
            .iter()
            .map(|color| {
                format!(
                    "0x{:02x}{:02x}{:02x}{:02x}",
                    color.a, color.r, color.g, color.b
                )
            })
            .collect();
        let _ = writeln!(out, "    {},", words.join(", "));
    }
    let _ = writeln!(out, "]");

    let image = GrayImage::from_raw(expected.width, expected.height, expected.pixels.clone())
        .context("the texture pixels do not fill its dimensions")?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png)?;
    Ok((out, png.into_inner()))
}

/// Returns the native bytes of the texture of a settings file and its PNG bytes.
pub fn read(source: &SourceFile, png: &[u8]) -> Result<Vec<u8>, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    let flag_keys: Vec<String> = [
        PALETTE_FLAGS.keys(PALETTE_PREFIX),
        UPLOAD_FLAGS.keys(UPLOAD_PREFIX),
    ]
    .concat();
    let mut known = vec![
        "schema_version",
        "storage",
        "saved_palette_address",
        "saved_pixel_address",
        "palette_rows",
        "colors_per_row",
        "color_key",
        "clut_origin",
        "image_origin",
        "texture_page",
        "alpha_fe",
        "output_format_control",
        "bits_per_color",
        "max_alpha_bits",
        "bits_per_pixel",
        "replacement_alpha",
        "render_mode",
        "active_palette_row",
        "palette",
    ];
    known.extend(flag_keys.iter().map(String::as_str));
    reader.known_keys(root, &known);
    let word = i64::from(u32::MAX);
    let pair = |reader: &mut Reader, key: &str, default: [u32; 2]| match root.contains_key(key) {
        true => reader
            .integers::<2>(root, key, 0, word)
            .map(|value| value as u32),
        false => default,
    };
    let palette: Vec<Color> = reader
        .optional_list(root, "palette", 0, word)
        .unwrap_or_default()
        .into_iter()
        .map(|value| {
            let [b, g, r, a] = (value as u32).to_le_bytes();
            Color { b, g, r, a }
        })
        .collect();
    let storage = match reader.optional_string(root, "storage").as_deref() {
        None | Some("indexed") => Storage::Indexed,
        Some("bgr555") => Storage::Bgr555,
        Some("legacy") => Storage::Legacy {
            addresses: [
                reader.integer(root, "saved_palette_address", 0, word) as u32,
                reader.integer(root, "saved_pixel_address", 0, word) as u32,
            ],
        },
        Some(_) => {
            reader.error(
                root.get("storage"),
                root,
                "`storage` is `indexed`, `bgr555`, or `legacy`",
            );
            Storage::Indexed
        }
    };
    let direct = storage == Storage::Bgr555;
    let colors_per_row = match direct {
        true => 0,
        false => reader.integer(root, "colors_per_row", 16, 256) as u32,
    };
    if !direct && source_depth(colors_per_row).is_none() {
        reader.error(
            root.get("colors_per_row"),
            root,
            "`colors_per_row` needs 16 or 256",
        );
    }
    let settings = Settings {
        storage: storage.clone(),
        palette,
        palette_rows: match direct {
            true => 0,
            false => reader.integer(root, "palette_rows", 1, 0xffff) as u32,
        },
        colors_per_row,
        color_key: reader.boolean(root, "color_key"),
        clut_origin: pair(&mut reader, "clut_origin", [0, 0]),
        image_origin: pair(&mut reader, "image_origin", [0, 0]),
        texture_page: root
            .contains_key("texture_page")
            .then(|| reader.integer(root, "texture_page", 0, word) as u32),
        alpha_fe: root
            .contains_key("alpha_fe")
            .then(|| reader.boolean(root, "alpha_fe")),
        output_format_control: reader.optional_integer(root, "output_format_control", 0, word, 0)
            as u32,
        bits_per_color: pair(&mut reader, "bits_per_color", [4, 8]),
        max_alpha_bits: reader.optional_integer(root, "max_alpha_bits", 0, word, 8) as u32,
        bits_per_pixel: pair(&mut reader, "bits_per_pixel", [8, 32]),
        palette_flags: PALETTE_FLAGS.read(&mut reader, root, PALETTE_PREFIX),
        replacement_alpha: reader.optional_integer(
            root,
            "replacement_alpha",
            i64::from(i32::MIN),
            i64::from(i32::MAX),
            255,
        ) as i32,
        render_mode: reader.optional_integer(root, "render_mode", 0, word, 4) as u32,
        upload_flags: UPLOAD_FLAGS.read(&mut reader, root, UPLOAD_PREFIX),
        active_palette_row: reader.optional_integer(root, "active_palette_row", 0, word, 0) as u32,
    };
    if !root.contains_key("clut_origin") || !root.contains_key("image_origin") {
        reader.error(
            None,
            root,
            "a texture needs `clut_origin` and `image_origin`",
        );
    }
    let image = image::load_from_memory_with_format(png, ImageFormat::Png);
    let texture = match (image, direct) {
        (Ok(image), true) => match image.as_rgba8() {
            Some(rgba) => {
                let (width, height) = rgba.dimensions();
                // Each channel keeps its upper five bits; alpha 128 and up sets bit 15.
                let pixels: Vec<u8> = rgba
                    .pixels()
                    .flat_map(|pixel| {
                        let [r, g, b, a] = pixel.0;
                        let word = u16::from(r >> 3)
                            | u16::from(g >> 3) << 5
                            | u16::from(b >> 3) << 10
                            | if a >= 128 { 0x8000 } else { 0 };
                        word.to_le_bytes()
                    })
                    .collect();
                build(settings, width, height, pixels).ok()
            }
            None => {
                reader.error(None, root, "a BGR555 texture image needs 8-bit RGBA pixels");
                None
            }
        },
        (Ok(image), false) => match image.as_luma8() {
            Some(gray) => {
                let (width, height) = gray.dimensions();
                if settings.palette.len() < settings.colors_per_row as usize {
                    reader.error(
                        root.get("palette"),
                        root,
                        "the palette needs at least one row",
                    );
                }
                if let Some(index) = gray
                    .as_raw()
                    .iter()
                    .find(|index| usize::from(**index) >= settings.palette.len())
                {
                    reader.error(
                        None,
                        root,
                        format!("the image uses index {index}, which the palette does not have"),
                    );
                }
                build(settings, width, height, gray.as_raw().clone()).ok()
            }
            None => {
                reader.error(
                    None,
                    root,
                    "the texture image needs 8-bit grayscale indexes",
                );
                None
            }
        },
        (Err(error), _) => {
            reader.error(
                None,
                root,
                format!("the texture image cannot be read: {error}"),
            );
            None
        }
    };
    let bytes = texture.map(|texture| native_bytes(&texture, &storage));
    match (reader.finish(source), bytes) {
        (None, Some(Ok(bytes))) => Ok(bytes),
        (Some(file), _) => Err(file),
        (None, _) => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: Vec::new(),
        }),
    }
}
