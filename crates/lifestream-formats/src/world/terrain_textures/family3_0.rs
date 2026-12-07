//! Supplies family 3 texture sources and native UV origins.
//!
//! The entries are in texture ID order.

use super::{TerrainTextureEntry, TerrainTextureSource as Source};

/// Lists the texture sources and source-page origins in texels.
pub(super) const ENTRIES: &[TerrainTextureEntry] = &[
    (Source::Static("hokola01.tex"), [0, 0]),
    (Source::Static("hokola02.tex"), [0, 128]),
    (Source::Static("snwfldl.tex"), [0, 64]),
    (Source::Static("snwfld2.tex"), [0, 192]),
];
