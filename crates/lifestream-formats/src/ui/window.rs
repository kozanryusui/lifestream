//! Reader and writer of `window.bin`, the glyph width table of the PC game.
//!
//! `window.bin` uses the gzip section framing of `KERNEL.BIN`
//! ([`gzip_sections`]). The stock file has three sections:
//!
//! | Index | Type | Content |
//! |-------|------|---------|
//! | 0 | 0 | Border and PlayStation font atlas, 4-bit TIM, 256 by 256 |
//! | 1 | 0 | Cursor atlas, 4-bit TIM, 256 by 252 |
//! | 2 | 1 | Glyph width table, a byte per glyph (1302 entries) |
//!
//! The PC game decompresses the type 0 sections and discards them; window
//! borders and fonts come from the `btl_win` and `usfont` textures of
//! `menu_us.lgp`. [`WindowBin`] therefore
//! holds only the glyph width table, and [`WindowBin::to_bytes`] writes
//! both type 0 sections empty.

use crate::common::compression::{gzip_sections, pack_gzip_sections};
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use std::io::{Read, Seek};

/// Section type of the two atlases that the PC game discards.
const ATLAS_TYPE: u16 = 0;

/// Section type of the glyph width table.
const GLYPH_WIDTH_TYPE: u16 = 1;

/// Glyph width table of `window.bin`.
#[derive(Debug, Clone)]
pub struct WindowBin {
    /// A byte per glyph: pre-advance in bits 7 to 5, cursor advance in bits 4 to 0.
    ///
    /// The index is the page offset plus the glyph byte; the pages start at
    /// 0 (base), 231 (`0xFA`), 441 (`0xFB`), 672 (`0xFC`), 882 (`0xFD`), and
    /// 1092 (`0xFE`). The stock table has 1302 entries; the game stores no
    /// length and does not check the index.
    pub glyph_widths: Vec<u8>,
}

impl WindowBin {
    /// Reads a packed `window.bin`.
    ///
    /// Fails unless the file holds three sections of types 0, 0, and 1, in
    /// the stock order.
    pub fn from_packed(data: &[u8]) -> Result<Self> {
        let sections = gzip_sections(data)?;
        let types: Vec<u16> = sections.iter().map(|(kind, _)| *kind).collect();
        ensure!(
            types == [ATLAS_TYPE, ATLAS_TYPE, GLYPH_WIDTH_TYPE],
            "window.bin has section types {types:?} instead of [0, 0, 1]"
        );
        let glyph_widths = sections
            .into_iter()
            .last()
            .map(|(_, payload)| payload)
            .context("the glyph width table is missing")?;
        Ok(Self { glyph_widths })
    }

    /// Returns the packed `window.bin`: two empty type 0 sections and the glyph width table.
    ///
    /// Fails when the table exceeds the 16-bit length fields of its header.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        pack_gzip_sections(&[
            (ATLAS_TYPE, &[]),
            (ATLAS_TYPE, &[]),
            (GLYPH_WIDTH_TYPE, &self.glyph_widths),
        ])
    }

    /// Decodes the metrics of a glyph index, or `None` when the index exceeds the table.
    pub fn glyph_metrics(&self, index: usize) -> Option<GlyphMetrics> {
        let raw = *self.glyph_widths.get(index)?;
        Some(GlyphMetrics {
            pre_advance: raw >> 5,
            draw_width: raw & 0x1f,
        })
    }
}

impl Parsable for WindowBin {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("window.bin")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        Self::from_packed(&data)
    }
}

/// Decoded glyph advance metrics from the width table, in logical screen pixels.
///
/// See [`WindowBin::glyph_metrics`] for the decode logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphMetrics {
    /// Horizontal offset applied before the glyph (bits 7 to 5 of the raw byte).
    pub pre_advance: u8,
    /// Cursor advance after the glyph draws (bits 4 to 0 of the raw byte).
    ///
    /// The game draws the full glyph cell; this value does not crop it.
    pub draw_width: u8,
}

impl GlyphMetrics {
    /// Total horizontal advance for this glyph.
    pub fn total_advance(&self) -> u8 {
        self.pre_advance.saturating_add(self.draw_width)
    }
}
