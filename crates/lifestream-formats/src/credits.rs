//! Ending credits line list (`people.bin` in `cd/cr_us.lgp`).
//!
//! The file holds 64-byte records without a header. Each record is one
//! scrolling line: a line style, a CLUT row, an x start, up to 48 glyph bytes
//! and the advance to the next line. Glyph bytes index cells of the style's
//! font texture; positions and advances are hi-res pixels (a 640 × 480
//! screen), twice the logical UI pixels.
//!
//! # Usage in lifestream
//!
//! The credits scene reads [`CreditLines`] once and draws the lines with the
//! fonts of `cr_us.lgp`.
//!
//! # Writing
//!
//! [`CreditLines::to_bytes`] writes the records back. The bytes after the
//! `0x7f` terminator of a stock record hold the tail of earlier lines: the
//! file was written from a 48-byte buffer that each line overwrites up to its
//! terminator. The writer keeps such a buffer, so stock lines write back
//! byte for byte. The game does not read these bytes.

use crate::Parsable;

use anyhow::{anyhow, ensure, Result};
use binrw::{helpers::until_eof, BinRead};

/// Glyph bytes of a record, including the terminator.
const GLYPH_BYTES: usize = 48;
/// Glyph byte that ends the line.
const LINE_END: u8 = 0x7f;
/// Glyph byte that moves the pen to the view centre.
const CENTER: u8 = 0x30;
/// Record size in bytes.
const RECORD_BYTES: usize = 0x40;

/// Selects the font texture and the atlas region of a credit line.
///
/// Raw values index the line renderers; the large styles draw 32 × 40 hi-res
/// pixel glyphs, the small styles 16 × 20 hi-res pixel glyphs with half the
/// advance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditLineStyle {
    /// Raw 0: `font.tim`, large glyphs.
    Font,
    /// Raw 1: `font_ub.tim`, large glyphs.
    FontUb,
    /// Raw 2: `font_ua.tim`, large glyphs.
    FontUa,
    /// Raw 3: `font_s.tim`, small glyphs from the top-left quarter.
    SmallTopLeft,
    /// Raw 4: `font_s.tim`, small glyphs from the bottom-left quarter.
    SmallBottomLeft,
    /// Raw 5: `font_s.tim`, small glyphs from the top-right quarter.
    SmallTopRight,
}

impl CreditLineStyle {
    /// Returns the raw record value of the style.
    fn raw(&self) -> i32 {
        match self {
            Self::Font => 0,
            Self::FontUb => 1,
            Self::FontUa => 2,
            Self::SmallTopLeft => 3,
            Self::SmallBottomLeft => 4,
            Self::SmallTopRight => 5,
        }
    }

    /// Builds a style from its raw record value.
    fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Font),
            1 => Some(Self::FontUb),
            2 => Some(Self::FontUa),
            3 => Some(Self::SmallTopLeft),
            4 => Some(Self::SmallBottomLeft),
            5 => Some(Self::SmallTopRight),
            _ => None,
        }
    }
}

/// Names a drawing step of a credit line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditGlyph {
    /// Draws atlas cell `0..=47` and advances the pen by its width.
    ///
    /// Cells `0..=25` are `A`..`Z`; cell 47 is a space.
    Cell(u8),
    /// Moves the pen to the horizontal centre of the credit view; two-column
    /// lines start their second column with it.
    Center,
}

/// A scrolling line of the ending credits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditLine {
    /// Font texture and atlas region of the glyphs.
    pub style: CreditLineStyle,
    /// CLUT row of the font texture.
    pub clut: u8,
    /// Pen start in hi-res pixels from the left edge of the credit view.
    ///
    /// The US file holds 0 in every record; the original replaces it with
    /// the start that centres the line when it loads the file.
    pub x: i32,
    /// Drawing steps in order; an empty line draws nothing.
    pub glyphs: Vec<CreditGlyph>,
    /// Distance to the next line in hi-res pixels.
    pub advance: u16,
}

/// The ending credits lines in scroll order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditLines {
    /// Lines in scroll order; the US file holds 539.
    pub lines: Vec<CreditLine>,
}

/// Raw 64-byte record of `people.bin`.
#[derive(BinRead)]
#[br(little)]
struct LineReader {
    /// Raw line style.
    style: i32,
    /// Raw CLUT row.
    clut: i32,
    /// Pen start in hi-res pixels.
    x: i32,
    /// Glyph bytes; [`LINE_END`] ends the line.
    glyphs: [u8; GLYPH_BYTES],
    /// Distance to the next line in hi-res pixels.
    advance: i32,
}

/// Raw record list of `people.bin`.
#[derive(BinRead)]
#[br(little)]
struct LinesReader {
    /// Records up to the end of the file.
    #[br(parse_with = until_eof)]
    lines: Vec<LineReader>,
}

impl CreditLine {
    /// Validates a raw record.
    fn from_reader(index: usize, line: LineReader) -> Result<Self> {
        let style = CreditLineStyle::from_raw(line.style)
            .ok_or_else(|| anyhow!("credit line {index} has the unknown style {}", line.style))?;
        let clut = u8::try_from(line.clut)
            .map_err(|_| anyhow!("credit line {index} has the CLUT row {}", line.clut))?;
        let advance = u16::try_from(line.advance)
            .map_err(|_| anyhow!("credit line {index} has the advance {}", line.advance))?;
        // Bytes above the centre control draw nothing.
        let glyphs = line
            .glyphs
            .iter()
            .take_while(|byte| **byte != LINE_END)
            .filter_map(|byte| match *byte {
                CENTER => Some(CreditGlyph::Center),
                cell if cell < CENTER => Some(CreditGlyph::Cell(cell)),
                _ => None,
            })
            .collect();
        Ok(Self {
            style,
            clut,
            x: line.x,
            glyphs,
            advance,
        })
    }
}

impl CreditLines {
    /// Returns the `people.bin` bytes of the lines.
    ///
    /// Fails when a line has more than 47 drawing steps, which leaves no room
    /// for the terminator, or a cell above 47.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(self.lines.len() * RECORD_BYTES);
        // Holds the glyph bytes of the earlier lines after the terminator.
        let mut buffer = [0u8; GLYPH_BYTES];
        for (index, line) in self.lines.iter().enumerate() {
            ensure!(
                line.glyphs.len() < GLYPH_BYTES,
                "credit line {index} has {} glyphs; the limit is {}",
                line.glyphs.len(),
                GLYPH_BYTES - 1
            );
            for (slot, glyph) in buffer.iter_mut().zip(&line.glyphs) {
                *slot = match glyph {
                    CreditGlyph::Cell(cell) if *cell < CENTER => *cell,
                    CreditGlyph::Cell(cell) => {
                        return Err(anyhow!("credit line {index} has the cell {cell}"))
                    }
                    CreditGlyph::Center => CENTER,
                };
            }
            if let Some(end) = buffer.get_mut(line.glyphs.len()) {
                *end = LINE_END;
            }
            data.extend_from_slice(&line.style.raw().to_le_bytes());
            data.extend_from_slice(&i32::from(line.clut).to_le_bytes());
            data.extend_from_slice(&line.x.to_le_bytes());
            data.extend_from_slice(&buffer);
            data.extend_from_slice(&i32::from(line.advance).to_le_bytes());
        }
        Ok(data)
    }
}

impl Parsable for CreditLines {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("people.bin")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let raw = LinesReader::read(reader)?;
        let lines = raw
            .lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| CreditLine::from_reader(index, line))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { lines })
    }
}
