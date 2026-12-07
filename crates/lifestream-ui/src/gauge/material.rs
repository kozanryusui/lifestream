//! Framed menu gauge material registration lives here.
//!
//! The material resolves a palette-indexed frame, evaluates the menu gauge's
//! vertex-color gradient in native menu pixels, and performs additive
//! composition in display-color space. Transparent frame pixels are
//! discarded, while surviving pixels enter the opaque 2D phase.

use crate::clip::{UiClipPlugin, UI_CLIP_BUFFER};

use bevy::{
    asset::{embedded_asset, AssetPath},
    prelude::*,
    reflect::Reflect,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dPlugin},
};

/// Height of the colored gauge fill in native menu pixels.
const GAUGE_FILL_HEIGHT_NATIVE_PIXELS: f32 = 12.0;

/// Plugin that registers [`UiGaugeMaterial`] and its embedded shader.
pub struct UiGaugeMaterialPlugin;

impl Plugin for UiGaugeMaterialPlugin {
    /// Registers the material asset pipeline used by framed menu gauges.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "material.wesl");
        if !app.is_plugin_added::<UiClipPlugin>() {
            app.add_plugins(UiClipPlugin);
        }
        app.add_plugins(Material2dPlugin::<UiGaugeMaterial>::default());
    }
}

/// Material that composites a display-space gauge fill over an indexed frame.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct UiGaugeMaterial {
    /// Indexed UI atlas stored as a palette index per texture pixel.
    #[texture(0, sample_type = "u_int")]
    atlas_texture: Handle<Image>,
    /// Palette texture with palette index on X and palette row on Y.
    #[texture(1)]
    palette_texture: Handle<Image>,
    /// Frame source rectangle in native menu texture pixels as `(x, y, width, height)`.
    #[uniform(2)]
    pub(super) frame_rect: Vec4,
    /// Gauge geometry as `(palette row, fill width, fill inset, fill height)` in native menu pixels.
    #[uniform(3)]
    pub(super) geometry: Vec4,
    /// Gauge fill color as normalized display-space RGBA channels.
    #[uniform(4)]
    pub(crate) fill_color: Vec4,
    /// Vertical fill origin measured from the frame's top in native menu texture pixels.
    #[uniform(5)]
    pub(super) fill_top: f32,
    /// Source texture pixels per logical UI pixel, retained for mutable fill conversion.
    pub(super) native_scale: f32,
    /// Window clip rectangles selected by the mesh's clip slot.
    #[storage(16, read_only)]
    clip_rects: Handle<ShaderBuffer>,
}

impl UiGaugeMaterial {
    /// Creates a framed gauge material from atlas resources and native menu geometry.
    pub fn new(
        atlas_texture: Handle<Image>,
        palette_texture: Handle<Image>,
        frame_rect: Vec4,
        palette_row: usize,
        fill_width: f32,
        fill_inset: f32,
        fill_color: Vec4,
    ) -> Self {
        Self {
            atlas_texture,
            palette_texture,
            frame_rect,
            geometry: Vec4::new(
                palette_row as f32,
                fill_width,
                fill_inset,
                GAUGE_FILL_HEIGHT_NATIVE_PIXELS,
            ),
            fill_color,
            fill_top: 0.0,
            native_scale: 2.0,
            clip_rects: UI_CLIP_BUFFER,
        }
    }
}

impl Material2d for UiGaugeMaterial {
    /// Returns the embedded vertex shader that forwards the window clip slot.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded framed-gauge fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Places surviving frame and fill pixels in Bevy's opaque 2D phase.
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }
}
