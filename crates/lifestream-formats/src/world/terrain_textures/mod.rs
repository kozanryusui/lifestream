//! Lists the terrain texture registry of each map family: texture names, animation frames, and native UV origins.
//!
//! The terrain meshes select textures by numeric ID. Only the executable
//! holds the names and UV origins of those IDs, so this module supplies them
//! as data. The entry index in the concatenated parts of a family is the
//! texture ID. Animated entries name their frames and the index of their
//! `wm.ta` timing record; the caller resolves the timing.

mod family0_0;
mod family0_1;
mod family0_2;
mod family2_0;
mod family3_0;

/// Pairs a texture source with its native U/V origin in source-page texels.
///
/// Renderers subtract the origin from the triangle U/V as a signed value.
pub type TerrainTextureEntry = (TerrainTextureSource, [u16; 2]);

/// Distinguishes static images from slots populated by texture animation.
#[derive(Debug, Clone)]
pub enum TerrainTextureSource {
    /// A TEX file supplies a static terrain image.
    Static(
        /// TEX filename under the world resource directory.
        &'static str,
    ),
    /// Ordered TEX frames with timing from the matching `wm.ta` record.
    Animated {
        /// Zero-based index into the `wm.ta` animation records.
        timing_index: usize,
        /// TEX filenames in playback order.
        frames: &'static [&'static str],
    },
}

/// Lists the surface (family 0) texture entries in texture ID order, in parts.
pub const SURFACE: &[&[TerrainTextureEntry]] =
    &[family0_0::ENTRIES, family0_1::ENTRIES, family0_2::ENTRIES];

/// Lists the underwater (family 2) texture entries in texture ID order, in parts.
pub const UNDERWATER: &[&[TerrainTextureEntry]] = &[family2_0::ENTRIES];

/// Lists the Great Glacier (family 3) texture entries in texture ID order, in parts.
pub const GLACIER: &[&[TerrainTextureEntry]] = &[family3_0::ENTRIES];
