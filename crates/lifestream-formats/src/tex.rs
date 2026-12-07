//! Parser for FF7 texture files (`.tex`).
//!
//! TEX files store raster image data used by field models and other visual
//! assets. The binary format supports multiple pixel formats (see
//! [`PixelFormat`](crate::common::image::PixelFormat)):
//!
//! - 4-bit or 8-bit paletted pixels with an embedded color palette
//! - 16-bit BGR555
//! - 24-bit BGR888
//! - 32-bit BGRA8888
//!
//! Paletted textures may contain multiple palettes; the parser applies
//! the first palette automatically when converting to RGBA via
//! [`TEX::rgba_data`]. For alternate palettes, use
//! [`TEX::to_rgba_with_palette`] which re-decodes from the stored
//! palette indices.
//!
//! The format also carries a version field: `1` for FF7 textures, `2` for
//! FF8 (which adds extra padding).
//!
//! # Color keys
//!
//! An 8-bit paletted texture can mark palette rows whose index 0 is
//! transparent. Without a per-row key table the header's global color-key flag
//! applies to every row; with the table, each row uses its own byte. The parser
//! sets the alpha of index 0 to zero in every keyed row, so decoded pixels and
//! palette consumers see the transparent key without a separate flag.
//!
//! [`TextureFile`] is the lossless layer: it keeps every header word and the
//! raw palette and writes the file back byte for byte. [`TEX`] is the
//! consumer view built from it.
//!

use crate::common::image::{Color, PixelData, PixelFormat};
use crate::Parsable;
use anyhow::Result;
use binrw::{binrw, BinRead, BinResult, BinWrite, Endian, Error as ReadError};
use log::debug;
use std::io::{Cursor, Read, Seek, SeekFrom};

/// A FF7 texture file (.tex).
#[derive(Debug)]
pub struct TEX {
    /// Height in pixels.
    pub height: usize,
    /// Width in pixels.
    pub width: usize,
    /// Pixel format declared in the file header.
    pub pixel_format: PixelFormat,
    /// Source palette Y origin in native texture VRAM rows, used to resolve packed palette selectors.
    pub palette_origin_y: u32,
    /// Palette table grouped by palette index, with the color key applied.
    palettes: Vec<Vec<Color>>,
    /// Palette table as stored, without the color key.
    stored_palettes: Vec<Vec<Color>>,
    /// Rows whose index 0 is transparent.
    pub color_key: ColorKey,
    /// Decoded image data in RGBA8 order (using palette 0 for indexed formats).
    rgba_data: Vec<u8>,
    /// Raw palette indices for indexed formats. One byte per pixel after
    /// expansion (4bpp nibbles are unpacked). `None` for direct-color formats.
    palette_indices: Option<Vec<u8>>,
}

impl Default for TEX {
    fn default() -> Self {
        Self {
            height: 1,
            width: 1,
            pixel_format: PixelFormat::BGRA8888,
            palette_origin_y: 0,
            palettes: Vec::new(),
            stored_palettes: Vec::new(),
            color_key: ColorKey::Global(false),
            rgba_data: vec![0, 0, 0, 0],
            palette_indices: None,
        }
    }
}

/// Texture file with every header word, as stored.
///
/// Words that the loader replaces or clears keep
/// their stored values, so the file writes back byte for byte.
#[binrw]
#[derive(Debug)]
pub struct TextureFile {
    /// Format version: 1 for FF7; 2 adds the word [`TextureFile::extension`]. The PC FF7 loader accepts only 1.
    pub version: u32,
    /// Output-format selection control; 0 allows truecolor conversion.
    pub output_format_control: u32,
    /// Global index-zero color-key flag.
    pub color_key: u32,
    /// Whether the palette has a nonblack color with source alpha `0xFE`.
    pub has_alpha_fe: u32,
    /// Source texture page index, derived from the image origin and the source depth.
    pub texture_page: u32,
    /// Allowed bits per color channel, minimum and maximum.
    pub bits_per_color: [u32; 2],
    /// Allowed alpha bits, minimum and maximum.
    pub alpha_bits: [u32; 2],
    /// Allowed bits per pixel, minimum and maximum.
    pub bits_per_pixel_range: [u32; 2],
    /// Palette allocation flags: `0x1` float records, `0x2` backup raw colors.
    pub palette_flags: u32,
    /// Declared palette row count; it can exceed the stored rows.
    pub palette_rows: u32,
    /// Colors per palette row.
    pub colors_per_row: u32,
    /// Source color depth in bits: 4 for 16-color rows, 8 for 256-color rows.
    pub source_depth: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pitch word; the loader sizes pixel reads without it.
    pub pitch: u32,
    /// Unused word after the pitch.
    pub unused_0x48: u32,
    /// Palette presence flag; with a palette, [`TextureFile::stored_colors`] colors follow the header.
    pub has_palette: u32,
    /// Index bit count of indexed storage.
    pub index_bits: u32,
    /// Indexed-format flag.
    pub indexed_format: u32,
    /// Number of stored palette colors.
    pub stored_colors: u32,
    /// Copy of [`TextureFile::colors_per_row`] in field files.
    pub colors_per_row_copy: u32,
    /// Palette memory address that the exporter saved; the loader replaces it.
    pub palette_address: u32,
    /// Bits per stored pixel.
    pub bits_per_pixel: u32,
    /// Bytes per stored pixel; selects the storage of [`TextureFile::pixels`].
    pub pixel_format: PixelFormat,
    /// Channel bit counts, masks, shifts, scaled bit counts, and maxima of direct-color storage.
    #[brw(magic(0u16))]
    pub channel_layout: [u32; 20],
    /// Per-row color-key table presence; with a table, [`TextureFile::key_table`] follows the pixels.
    pub has_key_table: u32,
    /// Color-key table address; the loader replaces it.
    pub key_table_address: u32,
    /// Replacement alpha for source alpha `0xFE`; negative values disable the replacement.
    pub replacement_alpha: i32,
    /// Texture render mode; material binding can replace it.
    pub render_mode: u32,
    /// Upload flags: byte 0 permits visible-black conversion, byte 1 bit 0 flips rows.
    pub upload_flags: u32,
    /// Palette row index that the header selects; the lossless layer keeps it.
    pub active_palette_row: u32,
    /// Pixel memory address that the exporter saved; the loader replaces it.
    pub pixel_address: u32,
    /// Upload buffer address; the loader replaces it.
    pub upload_address: u32,
    /// Source CLUT X and Y origin, in native VRAM 16-bit words and rows.
    pub clut_origin: [u32; 2],
    /// Source image X and Y origin, in native VRAM 16-bit words and rows.
    pub image_origin: [u32; 2],
    /// Extra header word of version 2 files; its meaning is not verified.
    #[br(if(version == 2))]
    pub extension: Option<u32>,
    /// Raw palette colors in BGRA order, without color-key changes.
    #[br(if(has_palette != 0), count = stored_colors)]
    pub palette: Vec<Color>,
    /// Pixel storage in row order: palette indexes or direct colors.
    #[br(parse_with = |reader, endian, args| read_bytes(reader, endian, args), args(width.checked_mul(height)
        .and_then(|count| usize::try_from(count).ok())
        .map(|count| PixelFormat::required_space(count, &pixel_format))
        .ok_or_else(|| ReadError::AssertFail { pos: 0, message: "texture pixel count overflow".to_owned() })?))]
    pub pixels: Vec<u8>,
    /// Per-row color-key bytes, one per declared palette row.
    #[br(if(has_key_table != 0), parse_with = |reader, endian, args| read_bytes(reader, endian, args), args(palette_rows as usize))]
    pub key_table: Vec<u8>,
    /// Bytes after the declared payload. Empty in every field texture. The
    /// battle textures `12.tex` and `magic/faiga/1.tex` store a shifted layout
    /// that the PC loader does not select, so most of their bytes land here.
    #[br(parse_with = read_rest)]
    pub trailing: Vec<u8>,
}

/// Reads every byte up to the end of the source.
#[binrw::parser(reader)]
fn read_rest() -> BinResult<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl TextureFile {
    /// Returns the bytes of the texture file.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}

impl Parsable for TextureFile {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("tex")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        Ok(Self::read_le(reader)?)
    }
}

/// Reads a byte payload bounded by the source length and available allocation capacity.
///
/// The binary reader supplies the byte count. The source implements [`Read`] and
/// [`Seek`] so truncated payloads fail before allocation.
fn read_bytes<R: Read + Seek>(
    reader: &mut R,
    _endian: Endian,
    (count,): (usize,),
) -> BinResult<Vec<u8>> {
    let start = reader.stream_position()?;
    let end = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(start))?;
    let available = end
        .checked_sub(start)
        .ok_or_else(|| ReadError::AssertFail {
            pos: start,
            message: "texture payload starts beyond EOF".to_owned(),
        })?;
    let count_u64 = u64::try_from(count).map_err(|error| ReadError::Custom {
        pos: start,
        err: Box::new(error),
    })?;
    if count_u64 > available {
        return Err(ReadError::AssertFail {
            pos: start,
            message: "texture payload exceeds remaining bytes".to_owned(),
        });
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(count)
        .map_err(|error| ReadError::Custom {
            pos: start,
            err: Box::new(error),
        })?;
    bytes.resize(count, 0);
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

impl TEX {
    /// Convert underlying pixel data to RGBA-ordered bytes.
    #[must_use]
    pub fn to_rgba(&self) -> Vec<u8> {
        self.rgba_data.clone()
    }

    /// Returns the decoded RGBA8 bytes.
    #[must_use]
    pub fn rgba_data(&self) -> &[u8] {
        &self.rgba_data
    }

    /// Returns all palettes from the texture header.
    #[must_use]
    pub fn palettes(&self) -> &[Vec<Color>] {
        &self.palettes
    }

    /// Returns a palette by index.
    #[must_use]
    pub fn palette(&self, index: usize) -> Option<&[Color]> {
        self.palettes.get(index).map(|palette| palette.as_slice())
    }

    /// Returns a palette row as stored, without the color key.
    pub fn stored_palette(&self, index: usize) -> Option<&[Color]> {
        self.stored_palettes
            .get(index)
            .map(|palette| palette.as_slice())
    }

    /// Returns the raw palette indices for indexed formats.
    ///
    /// One byte per pixel. Returns `None` for direct-color formats.
    #[must_use]
    pub fn palette_indices(&self) -> Option<&[u8]> {
        self.palette_indices.as_deref()
    }

    /// Decodes the image to RGBA using a specific palette.
    ///
    /// Only works for indexed (paletted) formats. Returns `None` if the
    /// texture is not paletted or the palette index is out of range.
    pub fn to_rgba_with_palette(&self, palette_index: usize) -> Option<Vec<u8>> {
        let indices = self.palette_indices.as_ref()?;
        let palette = self.palettes.get(palette_index)?;

        let mut rgba = Vec::with_capacity(indices.len() * 4);
        for &idx in indices {
            let color = palette.get(idx as usize)?;
            rgba.push(color.r);
            rgba.push(color.g);
            rgba.push(color.b);
            rgba.push(color.a);
        }
        Some(rgba)
    }
}

impl Parsable for TEX {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("tex")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let file = TextureFile::read_le(reader)?;

        debug!(
            "version: {:?}, format: {:?}, width: {:?}, height: {:?}",
            file.version, file.pixel_format, file.width, file.height
        );
        debug!(
            "number of palettes: {:?}, colors per palette: {:?}, color keys: {:?}",
            file.palette_rows,
            file.colors_per_row,
            file.has_key_table != 0
        );

        let width = file.width.try_into()?;
        let height = file.height.try_into()?;
        let pixel_data = PixelData::from_vec(file.pixels, &file.pixel_format);

        let palette_colors_count = file.colors_per_row as usize;
        let mut palettes = if palette_colors_count == 0 {
            Vec::new()
        } else {
            file.palette
                .chunks(palette_colors_count)
                .map(|chunk| chunk.to_vec())
                .collect::<Vec<Vec<Color>>>()
        };
        let stored_palettes = palettes.clone();
        let color_key = if file.has_key_table != 0 {
            ColorKey::PerRow(file.key_table.iter().map(|flag| *flag != 0).collect())
        } else {
            ColorKey::Global(file.color_key != 0)
        };
        // The key applies to one-byte indexed sources only.
        if matches!(file.pixel_format, PixelFormat::Paletted) {
            for (row, palette) in palettes.iter_mut().enumerate() {
                if let Some(first) = palette.first_mut().filter(|_| color_key.keys(row)) {
                    first.a = 0;
                }
            }
        }

        let (rgba_data, palette_indices) = if file.has_palette != 0 {
            let palette = palettes
                .first()
                .ok_or(anyhow::anyhow!("indexed TEX is missing palette entries"))?;
            // Palette selection depends on runtime data in FF7. For static TEX decoding
            // we use the first palette and keep all palettes available to callers.
            let indices = pixel_data.expand_indices(width, height)?;
            let rgba = pixel_data
                .decode_rgba(width, height, Some(palette.as_slice()))?
                .into_vec();
            (rgba, Some(indices))
        } else {
            let rgba = pixel_data.decode_rgba(width, height, None)?.into_vec();
            (rgba, None)
        };

        Ok(Self {
            height,
            width,
            pixel_format: file.pixel_format,
            palette_origin_y: file.clut_origin[1],
            palettes,
            stored_palettes,
            color_key,
            rgba_data,
            palette_indices,
        })
    }
}

/// Selects the palette rows whose index 0 is transparent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorKey {
    /// Every row keys index 0, or none does.
    Global(bool),
    /// Each listed row keys index 0 or not; rows past the list do not.
    PerRow(Vec<bool>),
}

impl ColorKey {
    /// Reports whether palette row `row` keys index 0.
    pub fn keys(&self, row: usize) -> bool {
        match self {
            Self::Global(keyed) => *keyed,
            Self::PerRow(rows) => rows.get(row).copied().unwrap_or(false),
        }
    }
}

impl TryFrom<&[u8]> for TEX {
    type Error = anyhow::Error;
    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }
}
