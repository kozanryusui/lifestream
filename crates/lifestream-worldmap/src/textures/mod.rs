//! Owns boot terrain images and scene-local material bindings.
//!
//! Loading deduplicates images. Each texture slot retains its own origin and
//! sequence; elapsed-time playback changes bindings without changing mesh UVs.

mod clock;
mod load;
mod playback;

pub(crate) use load::load;
pub(crate) use playback::{TerrainTextureCatalog, TerrainTextures};

use bevy::prelude::*;
use std::num::NonZeroU8;

/// Describes a material's frame sequence and texel origin.
#[derive(Clone)]
pub(crate) struct TextureSlot {
    /// Source-page origin in texels, subtracted before repeating texture sampling.
    pub origin: Vec2,
    /// Image and reciprocal dimensions displayed at sequence index zero.
    pub first: (Handle<Image>, Vec2),
    /// Image and reciprocal dimensions for later sequence indices.
    pub following: Vec<(Handle<Image>, Vec2)>,
    /// Callback count per frame; static slots use a single frame.
    pub divisor: NonZeroU8,
}
