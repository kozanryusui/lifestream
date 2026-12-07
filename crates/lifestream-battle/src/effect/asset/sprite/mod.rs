//! Binds effect sprite texture pages and prepares camera-facing frame geometry.
//!
//! Catalog owners bind texture pages and own these meshes. Native sprite-plane X/Y
//! becomes Bevy local (x, -y), scaled by eight native view units per source unit.
//! Runtime owners supply camera orientation, transforms, tint and frame selection.

mod geometry;

pub(crate) use geometry::{prepare_atlas, prepare_single_texture, prepare_texture_pages};

use bevy::prelude::*;

/// Identifies a texture within the sprite bank's catalog-owned material bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpriteTextureId(
    /// Owner-selected zero-based texture identity, checked before playback.
    pub usize,
);

/// Resolves a source texture-page key to an effect-owned texture.
pub(crate) struct TexturePageBinding {
    /// Catalog-owned texture/palette identity used to select the runtime material.
    pub texture: SpriteTextureId,
    /// Bound texture width and height in pixels; both must be finite and positive.
    pub dimensions: Vec2,
}

/// Retains a frame's consecutive texture runs in source drawing order.
pub(crate) struct SpriteFrameMeshes {
    /// Catalog-owned textured mesh parts; an empty frame emits no geometry.
    pub parts: Vec<SpriteMeshPart>,
}

/// Supplies geometry for a consecutive run bound to a texture.
pub(crate) struct SpriteMeshPart {
    /// Catalog-owned texture identity required by every quad in this part.
    pub texture: SpriteTextureId,
    /// Camera-plane geometry in Bevy battle world units with normalized UVs.
    pub mesh: Mesh,
}
