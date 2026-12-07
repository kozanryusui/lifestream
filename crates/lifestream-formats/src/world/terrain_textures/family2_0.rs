//! Supplies family 2 texture sources and native UV origins.
//!
//! The entries are in texture ID order.

use super::{TerrainTextureEntry, TerrainTextureSource as Source};

/// Lists the texture sources and source-page origins in texels.
pub(super) const ENTRIES: &[TerrainTextureEntry] = &[
    (Source::Static("cltr.tex"), [0, 0]),
    (Source::Static("lake_a.tex"), [0, 0]),
    (Source::Static("rock.tex"), [0, 0]),
    (Source::Static("scave.tex"), [0, 0]),
    (Source::Static("ssand.tex"), [0, 0]),
    (Source::Static("swall02.tex"), [0, 0]),
    (Source::Static("sng01.tex"), [128, 0]),
    (Source::Static("sng02.tex"), [128, 0]),
];
