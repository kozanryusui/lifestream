//! Palette section parsing for FF7 field files.
//!
//! The palette section stores color rows used by paletted background
//! textures. [`PaletteSection`] keeps the raw 16-bit RGB555 words and the
//! header words, so it writes back without loss. [`PaletteSection::colors`]
//! converts the rows to [`Color`] (BGRA8888) for rendering; raw `0x8000`
//! entries become visible near-black colors. The rows are indexed by
//! [`Tile::active_palette_index`](super::background::Tile) when rendering
//! background tiles.
use crate::common::image::Color;
use binrw::{
    io::{Read, Seek, Write},
    BinRead, BinResult, BinWrite, Endian,
};

/// Size of the inner header in bytes: size word, two origin words, row length, and row count.
const HEADER_SIZE: u32 = 12;

/// Converts a field background palette `RGB555` word to BGRA8888.
fn field_palette_color_from_rgb555(raw_color: u16) -> Color {
    if raw_color == 0x8000 {
        Color {
            b: 1,
            g: 1,
            r: 1,
            a: 255,
        }
    } else {
        Color::from_rgb555(raw_color)
    }
}

/// Palette section with raw color rows.
#[derive(Debug)]
pub struct PaletteSection {
    /// Difference between the stored inner size word and the computed size
    /// `12 + 2 * colors_per_row * rows`, in bytes.
    ///
    /// The value is zero except in field `onna_4`, which stores `-512`. The
    /// PC game does not read the size word.
    pub size_bias: i64,
    /// X origin word of the palette area. Always 0 in stock; the PC game does not use it.
    pub origin_x: u16,
    /// Y origin word of the palette area. Always 480 in stock; the PC game does not use it.
    pub origin_y: u16,
    /// Number of colors in each row, at most 256. Always 256 in stock.
    pub colors_per_row: u16,
    /// Color rows of raw RGB555 words, bit 15 included. Each row has
    /// [`PaletteSection::colors_per_row`] entries.
    pub rows: Vec<Vec<u16>>,
}

impl PaletteSection {
    /// Returns the rows as BGRA8888 colors, with raw `0x8000` as visible near-black.
    pub fn colors(&self) -> Vec<Vec<Color>> {
        self.rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|raw| field_palette_color_from_rgb555(*raw))
                    .collect()
            })
            .collect()
    }

    /// Returns the inner size word computed from the row layout, without the bias.
    fn computed_size(colors_per_row: u16, row_count: usize) -> Option<i64> {
        let colors = usize::from(colors_per_row).checked_mul(row_count)?;
        i64::try_from(colors.checked_mul(2)?)
            .ok()?
            .checked_add(i64::from(HEADER_SIZE))
    }
}

impl BinRead for PaletteSection {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<Self> {
        let size = u32::read_options(reader, endian, ())?;
        let origin_x = u16::read_options(reader, endian, ())?;
        let origin_y = u16::read_options(reader, endian, ())?;
        let colors_per_row = u16::read_options(reader, endian, ())?;
        let row_count = u16::read_options(reader, endian, ())?;

        let mut rows = Vec::with_capacity(usize::from(row_count));
        for _ in 0..row_count {
            let mut row = Vec::with_capacity(usize::from(colors_per_row));
            for _ in 0..colors_per_row {
                row.push(u16::read_options(reader, endian, ())?);
            }
            rows.push(row);
        }
        let computed = Self::computed_size(colors_per_row, rows.len()).ok_or_else(|| {
            binrw::Error::AssertFail {
                pos: reader.stream_position().unwrap_or(0),
                message: "palette size overflows".to_string(),
            }
        })?;

        Ok(Self {
            size_bias: i64::from(size) - computed,
            origin_x,
            origin_y,
            colors_per_row,
            rows,
        })
    }
}

impl BinWrite for PaletteSection {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(
        &self,
        writer: &mut W,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<()> {
        let fail = |writer: &mut W, message: &str| binrw::Error::AssertFail {
            pos: writer.stream_position().unwrap_or(0),
            message: message.to_string(),
        };
        if self
            .rows
            .iter()
            .any(|row| row.len() != usize::from(self.colors_per_row))
        {
            return Err(fail(writer, "a palette row differs from the row length"));
        }
        let row_count = u16::try_from(self.rows.len())
            .map_err(|_| fail(writer, "palette row count exceeds u16"))?;
        let size = Self::computed_size(self.colors_per_row, self.rows.len())
            .and_then(|size| size.checked_add(self.size_bias))
            .and_then(|size| u32::try_from(size).ok())
            .ok_or_else(|| fail(writer, "palette size does not fit u32"))?;

        size.write_options(writer, endian, ())?;
        self.origin_x.write_options(writer, endian, ())?;
        self.origin_y.write_options(writer, endian, ())?;
        self.colors_per_row.write_options(writer, endian, ())?;
        row_count.write_options(writer, endian, ())?;
        for row in &self.rows {
            for raw in row {
                raw.write_options(writer, endian, ())?;
            }
        }
        Ok(())
    }
}
