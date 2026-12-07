//! Parses direct `STAGEnn.DAT` stage packages.
//!
//! A direct stage package starts with a section count and that many section
//! offsets; the last section ends at the end of the file. Supernova loads
//! `STAGE57.DAT` this way and draws its meshes as effect geometry. The split
//! `STAGEnn` members that build the ordinary arena use other parsers.
//!
//! # Sections
//!
//! | Section | Content |
//! | --- | --- |
//! | `0` | Eight-byte stage record ([`StagePresentation`]) |
//! | `1..count-2` | Layout-zero LMD meshes ([`LmdMesh`]) |
//! | `count-1` | Embedded TIM texture with 8-bit pixels ([`IndexedTim`]) |
//!
//! An offset's high bit selects a render-request mode for its mesh. No local
//! package sets it; the parser masks it and keeps the mesh.

use super::{
    lmd::{read_mesh, LmdMesh},
    StagePresentation,
};
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};

/// Maximum section count accepted from a direct stage header.
const MAX_SECTIONS: u32 = 256;

/// Mask that removes the render-mode bit from a section offset.
const OFFSET_MASK: u32 = 0x7fff_ffff;

/// Supplies the stage record, meshes and texture of a direct stage package.
#[derive(Debug)]
pub struct DirectStage {
    /// Section 0 stage record.
    pub presentation: StagePresentation,
    /// LMD meshes of sections `1..count-2`; package section `n` is entry `n - 1`.
    pub meshes: Vec<LmdMesh>,
    /// Embedded texture of the last section.
    pub texture: IndexedTim,
}

/// Supplies an 8-bit indexed TIM texture with all its palette rows.
///
/// Mesh palette selectors address a row as `clut_y - palette_origin.y`.
#[derive(Debug)]
pub struct IndexedTim {
    /// Palette framebuffer position `(x, y)` in 16-bit words and rows.
    pub palette_origin: [u16; 2],
    /// Palette rows of 256 BGR555 color words; bit 15 is the semitransparency bit.
    pub palettes: Vec<Vec<u16>>,
    /// Image framebuffer position `(x, y)` in 16-bit words and rows.
    pub image_origin: [u16; 2],
    /// Decoded image width in pixels, two pixels per 16-bit word.
    pub width: u16,
    /// Image height in pixel rows.
    pub height: u16,
    /// Palette indices in row order, `width * height` bytes.
    pub pixels: Vec<u8>,
}

/// Reads a TIM block header.
#[derive(BinRead)]
#[br(little)]
struct TimBlock {
    /// Block length in bytes, including this 12-byte header.
    length: u32,
    /// Framebuffer X in 16-bit words.
    x: u16,
    /// Framebuffer Y in rows.
    y: u16,
    /// Width in 16-bit words (image) or colors (palette).
    width: u16,
    /// Height in rows (image) or palette rows (palette).
    height: u16,
}

/// Reads an embedded TIM with an 8-bit pixel mode and a palette block.
fn read_tim(bytes: &[u8]) -> Result<IndexedTim> {
    let mut cursor = Cursor::new(bytes);
    let magic = u32::read_le(&mut cursor)?;
    let flags = u32::read_le(&mut cursor)?;
    ensure!(magic == 0x10, "direct stage texture is not a TIM");
    // Flags 0x09: palette flag 0x08 and pixel mode 1 (8 bits per pixel).
    ensure!(
        flags == 0x09,
        "direct stage texture requires 8-bit pixels with a palette"
    );
    let palette = TimBlock::read(&mut cursor)?;
    let colors = usize::from(palette.width) * usize::from(palette.height);
    ensure!(
        palette.width == 256
            && palette.height > 0
            && usize::try_from(palette.length)? == 12 + colors * 2,
        "direct stage palette block is invalid"
    );
    let mut palettes = Vec::with_capacity(usize::from(palette.height));
    for _ in 0..palette.height {
        let mut row = Vec::with_capacity(256);
        for _ in 0..256 {
            row.push(u16::read_le(&mut cursor)?);
        }
        palettes.push(row);
    }
    let image = TimBlock::read(&mut cursor)?;
    // An 8-bit image stores two pixels in each 16-bit word.
    let width = image
        .width
        .checked_mul(2)
        .context("direct stage image width overflows")?;
    let size = usize::from(width) * usize::from(image.height);
    ensure!(
        usize::try_from(image.length)? == 12 + size,
        "direct stage image block length is invalid"
    );
    let start = usize::try_from(cursor.position())?;
    let pixels = bytes
        .get(start..start + size)
        .context("direct stage image exceeds its section")?
        .to_vec();
    ensure!(
        start + size == bytes.len(),
        "direct stage texture has trailing bytes"
    );
    Ok(IndexedTim {
        palette_origin: [palette.x, palette.y],
        palettes,
        image_origin: [image.x, image.y],
        width,
        height: image.height,
        pixels,
    })
}

impl Parsable for DirectStage {
    /// Recognizes `stageNN.dat` names.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.strip_prefix("stage")
            .and_then(|rest| rest.strip_suffix(".dat"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Reads the section table, the stage record, every mesh and the texture.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let mut cursor = Cursor::new(bytes.as_slice());
        let count = u32::read_le(&mut cursor)?;
        ensure!(
            (3..=MAX_SECTIONS).contains(&count),
            "direct stage section count is invalid"
        );
        let mut offsets = Vec::new();
        for _ in 0..count {
            offsets.push(usize::try_from(u32::read_le(&mut cursor)? & OFFSET_MASK)?);
        }
        let mut sections = Vec::with_capacity(offsets.len());
        for (index, start) in offsets.iter().enumerate() {
            let end = offsets.get(index + 1).copied().unwrap_or(bytes.len());
            ensure!(
                *start <= end && end <= bytes.len(),
                "direct stage section {index} exceeds the package"
            );
            sections.push(
                bytes
                    .get(*start..end)
                    .context("direct stage section is out of range")?,
            );
        }
        let (first, rest) = sections
            .split_first()
            .context("direct stage has no sections")?;
        let (last, meshes) = rest
            .split_last()
            .context("direct stage has no texture section")?;
        let presentation = StagePresentation::from_reader(&mut Cursor::new(*first))?;
        let meshes = meshes
            .iter()
            .enumerate()
            .map(|(index, section)| {
                read_mesh(&mut Cursor::new(*section))
                    .with_context(|| format!("direct stage section {} mesh", index + 1))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            presentation,
            meshes,
            texture: read_tim(last)?,
        })
    }
}
