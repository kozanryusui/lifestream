//! Palette-indexed UI sprite material.
//!
//! Text, numbers, cursors, and shop icons share a texture atlas that stores
//! palette indices instead of decoded RGBA pixels. The material resolves those
//! indices through a palette texture and performs bilinear filtering in the
//! fragment shader. Each material instance selects a palette row while sharing
//! the same atlas and palette image handles.

use crate::clip::{UiClipPlugin, UI_CLIP_BUFFER};

use bevy::{
    asset::{embedded_asset, AssetPath},
    prelude::*,
    reflect::Reflect,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dPlugin},
};

/// Plugin that registers [`UiGlyphMaterial`] and its embedded shader.
pub struct UiGlyphMaterialPlugin;

impl Plugin for UiGlyphMaterialPlugin {
    /// Registers the material asset pipeline used by UI glyph quads.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "material.wesl");
        if !app.is_plugin_added::<UiClipPlugin>() {
            app.add_plugins(UiClipPlugin);
        }
        app.add_plugins(Material2dPlugin::<UiGlyphMaterial>::default());
    }
}

/// Material that resolves indexed UI sprite pixels through a palette row.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct UiGlyphMaterial {
    /// Indexed glyph atlas stored as one palette index per texel.
    #[texture(0, sample_type = "u_int")]
    pub(crate) atlas_texture: Handle<Image>,
    /// Palette texture with palette index on X and palette row on Y.
    #[texture(1)]
    pub palette_texture: Handle<Image>,
    /// Stores the palette row on X and clip enable flag on Y; Z and W are reserved.
    #[uniform(2)]
    pub params: Vec4,
    /// Stores left, right, bottom, and top boundaries in logical world coordinates.
    #[uniform(3)]
    pub(crate) clip_rect: Vec4,
    /// Window clip rectangles selected by the mesh's clip slot.
    #[storage(16, read_only)]
    clip_rects: Handle<ShaderBuffer>,
}

impl UiGlyphMaterial {
    /// Creates a material for the given atlas, palette texture, and palette row.
    pub fn new(
        atlas_texture: Handle<Image>,
        palette_texture: Handle<Image>,
        palette_row: usize,
    ) -> Self {
        Self {
            atlas_texture,
            palette_texture,
            params: Vec4::new(palette_row as f32, 0.0, 0.0, 0.0),
            clip_rect: Vec4::ZERO,
            clip_rects: UI_CLIP_BUFFER,
        }
    }

    /// Returns a material variant clipped to left, right, bottom, and top logical world coordinates.
    pub(crate) fn with_clip_rect(&self, clip_rect: Vec4) -> Self {
        let mut material = self.clone();
        material.params.y = 1.0;
        material.clip_rect = clip_rect;
        material
    }
}

impl Material2d for UiGlyphMaterial {
    /// Returns the embedded vertex shader that forwards the window clip slot.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded glyph fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the blend mode used by anti-aliased palette glyphs.
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
