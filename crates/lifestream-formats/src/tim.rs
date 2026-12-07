//! Parses PSX TIM images (`.tim`).
//!
//! A TIM file starts with the magic word `0x10` and a flag word. Flag bits
//! `0..=2` select the pixel depth; bit `3` marks a CLUT block. Each block
//! starts with its byte length (including the 12 byte header), a VRAM
//! position and a size in 16-bit words:
//!
//! | Block | Content |
//! | --- | --- |
//! | CLUT | Palette rows of 16-bit colors; the width is the colors per row |
//! | Image | Pixel words; 4-bit pixels pack four per word, 8-bit pixels two |
//!
//! Colors use the PSX 15-bit layout: red in bits `0..=4`, green in `5..=9`,
//! blue in `10..=14` and the semi-transparency bit `15`. Color `0` is
//! transparent.
//!
//! [`TimFile`] is the lossless layer: it keeps both blocks as stored and
//! writes them back byte for byte. [`TIM`] is the consumer view.
//!
//! # Usage in lifestream
//!
//! The Fort Condor minigame shows its help image from `ehelp.tim`.

use crate::{
    common::image::{Color, RgbaImage},
    Parsable,
};

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::Cursor;

/// Magic word of a TIM file.
const MAGIC: u32 = 0x10;
/// Flag bit of a CLUT block.
const CLUT_FLAG: u32 = 8;
/// Bytes of a block header: length, position and size.
const BLOCK_HEADER: u32 = 12;

/// Selects the pixel layout of a TIM image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimDepth {
    /// 4-bit palette indices, four per word.
    Indexed4,
    /// 8-bit palette indices, two per word.
    Indexed8,
    /// 15-bit colors, one per word.
    Direct16,
}

/// Holds a TIM image.
#[derive(Debug, Clone)]
pub struct TIM {
    /// Pixel layout.
    pub depth: TimDepth,
    /// Palette rows of 15-bit colors; empty for [`TimDepth::Direct16`].
    pub palettes: Vec<Vec<u16>>,
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Pixel values in row order: palette indices or 15-bit colors.
    pub pixels: Vec<u16>,
}

/// Block header and payload.
#[derive(BinRead)]
#[br(little)]
struct Block {
    /// Byte length including this header.
    length: u32,
    /// VRAM X position in words.
    _x: u16,
    /// VRAM Y position in rows.
    _y: u16,
    /// Width in words.
    width: u16,
    /// Height in rows.
    height: u16,
    /// Payload words.
    #[br(count = usize::from(width) * usize::from(height))]
    words: Vec<u16>,
}

impl TIM {
    /// Returns the image as RGBA pixels with the colors of palette row
    /// `palette`; direct-color images ignore the row.
    pub fn decode_rgba(&self, palette: usize) -> Result<RgbaImage> {
        let row = match self.depth {
            TimDepth::Direct16 => None,
            _ => Some(
                self.palettes
                    .get(palette)
                    .with_context(|| format!("palette row {palette} missing"))?,
            ),
        };
        let mut data = Vec::with_capacity(self.pixels.len() * 4);
        for pixel in &self.pixels {
            let value = match row {
                Some(row) => *row
                    .get(usize::from(*pixel))
                    .with_context(|| format!("palette index {pixel} outside the row"))?,
                None => *pixel,
            };
            let color = Color::from_rgb555(value);
            data.extend_from_slice(&[color.r, color.g, color.b, color.a]);
        }
        Ok(RgbaImage::new(self.width, self.height, data)?)
    }
}

impl Parsable for TIM {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("tim")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let magic: u32 = reader.read_le()?;
        ensure!(magic == MAGIC, "TIM magic {magic:#x}");
        let flags: u32 = reader.read_le()?;
        let depth = match flags & 7 {
            0 => TimDepth::Indexed4,
            1 => TimDepth::Indexed8,
            2 => TimDepth::Direct16,
            other => bail!("unsupported TIM depth {other}"),
        };
        let palettes = if flags & CLUT_FLAG != 0 {
            let clut: Block = reader.read_le()?;
            ensure!(clut.length >= BLOCK_HEADER, "CLUT block length");
            ensure!(clut.width > 0, "empty CLUT row");
            clut.words
                .chunks(usize::from(clut.width))
                .map(<[u16]>::to_vec)
                .collect()
        } else {
            ensure!(depth == TimDepth::Direct16, "indexed TIM without a CLUT");
            Vec::new()
        };
        let image: Block = reader.read_le()?;
        ensure!(image.length >= BLOCK_HEADER, "image block length");
        let words_wide = usize::from(image.width);
        let height = usize::from(image.height);
        let (width, pixels) = match depth {
            TimDepth::Indexed4 => (
                words_wide * 4,
                image
                    .words
                    .iter()
                    .flat_map(|word| (0..4).map(move |nibble| (word >> (nibble * 4)) & 0xf))
                    .collect(),
            ),
            TimDepth::Indexed8 => (
                words_wide * 2,
                image
                    .words
                    .iter()
                    .flat_map(|word| [word & 0xff, word >> 8])
                    .collect(),
            ),
            TimDepth::Direct16 => (words_wide, image.words),
        };
        Ok(Self {
            depth,
            palettes,
            width,
            height,
            pixels,
        })
    }
}

/// Block of a TIM texture: a palette or an image.
#[derive(Debug, Clone)]
pub struct TimBlock {
    /// Framebuffer X in 16-bit words.
    pub x: u16,
    /// Framebuffer Y in rows.
    pub y: u16,
    /// Width in 16-bit words: colors per palette row, or image words per row.
    pub width: u16,
    /// Rows.
    pub height: u16,
    /// Block data: little-endian BGR555 colors or packed pixel indexes.
    pub data: Vec<u8>,
}

/// TIM texture with its blocks as stored.
#[derive(Debug, Clone)]
pub struct TimFile {
    /// Flags word: pixel depth in bits 0 and 1 (0: 4-bit, 1: 8-bit), palette present in bit 3.
    pub flags: u32,
    /// Palette block, present when bit 3 of `flags` is set.
    pub palette: Option<TimBlock>,
    /// Image block.
    pub image: TimBlock,
}

/// Reads a TIM block: its byte length with the 12-byte header, origin, size, and data.
fn read_block(cursor: &mut Cursor<&[u8]>) -> Result<TimBlock> {
    let length = usize::try_from(u32::read_le(cursor)?)?;
    let x = u16::read_le(cursor)?;
    let y = u16::read_le(cursor)?;
    let width = u16::read_le(cursor)?;
    let height = u16::read_le(cursor)?;
    let size = length
        .checked_sub(12)
        .context("TIM block is shorter than its header")?;
    ensure!(
        size == 2 * usize::from(width) * usize::from(height),
        "TIM block length does not match its size"
    );
    let start = usize::try_from(cursor.position())?;
    let end = start.checked_add(size).context("TIM block size overflow")?;
    let data = cursor
        .get_ref()
        .get(start..end)
        .context("TIM block exceeds the texture")?
        .to_vec();
    cursor.set_position(u64::try_from(end)?);
    Ok(TimBlock {
        x,
        y,
        width,
        height,
        data,
    })
}

/// Appends a TIM block with its derived length.
fn write_block(out: &mut Vec<u8>, block: &TimBlock) -> Result<()> {
    ensure!(
        block.data.len() == 2 * usize::from(block.width) * usize::from(block.height),
        "TIM block data does not match its size"
    );
    out.extend_from_slice(&u32::try_from(12 + block.data.len())?.to_le_bytes());
    for value in [block.x, block.y, block.width, block.height] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&block.data);
    Ok(())
}

impl TimFile {
    /// Reads a TIM texture and requires it to end at the end of the input.
    pub fn from_section(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        ensure!(
            u32::read_le(&mut cursor)? == MAGIC,
            "the TIM signature is missing"
        );
        let flags = u32::read_le(&mut cursor)?;
        let palette = match flags & 8 {
            0 => None,
            _ => Some(read_block(&mut cursor)?),
        };
        let image = read_block(&mut cursor)?;
        ensure!(
            usize::try_from(cursor.position())? == bytes.len(),
            "the TIM texture has trailing bytes"
        );
        Ok(Self {
            flags,
            palette,
            image,
        })
    }

    /// Returns the bytes of the texture.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            self.palette.is_some() == (self.flags & 8 != 0),
            "the TIM palette flag does not match the palette"
        );
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        if let Some(palette) = &self.palette {
            write_block(&mut out, palette)?;
        }
        write_block(&mut out, &self.image)?;
        Ok(out)
    }
}
