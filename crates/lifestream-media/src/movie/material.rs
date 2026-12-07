//! Planar movie video material lives here.
//!
//! Movie decode produces `Yuv420P` planes. This material binds those planes as
//! three single-channel textures and resolves BT.601 limited-range RGB in the
//! fragment shader. The vertex shader places the quad at the screen rectangle
//! the movie surface writes, and keeps the surface depth from the drawing
//! camera so looped movies can stay behind scene geometry such as field
//! background tiles. The movie surface owns
//! the texture handles and updates them when playback presents a decoded frame.

use bevy::{
    asset::{embedded_asset, embedded_path, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

/// Plugin that registers [`MovieMaterial`] and its embedded shader.
pub struct MovieMaterialPlugin;

impl Plugin for MovieMaterialPlugin {
    /// Registers the material asset pipeline used by movie quads.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "movie_material.wesl");
        app.add_plugins(MaterialPlugin::<MovieMaterial>::default());
    }
}

/// Material that draws planar `Yuv420P` movie textures at a screen rectangle of the drawing camera.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct MovieMaterial {
    /// Luma [`Image`] texture with one byte per decoded movie texture pixel.
    #[texture(0)]
    #[sampler(1)]
    pub y_texture: Handle<Image>,
    /// Chroma-blue [`Image`] texture with one byte per 2x2 decoded movie texture-pixel block.
    #[texture(2)]
    #[sampler(3)]
    pub u_texture: Handle<Image>,
    /// Chroma-red [`Image`] texture with one byte per 2x2 decoded movie texture-pixel block.
    #[texture(4)]
    #[sampler(5)]
    pub v_texture: Handle<Image>,
    /// Movie rectangle in the drawing camera's normalized device coordinates.
    ///
    /// Stores `(min_x, min_y, max_x, max_y)` with Y up and `-1..=1` across the
    /// camera viewport. [`Vec4::ZERO`] hides the quad until the surface places it.
    #[uniform(6)]
    pub screen_rect: Vec4,
}

impl MovieMaterial {
    /// Creates a material for the given `Yuv420P` plane textures.
    pub fn new(
        y_texture: Handle<Image>,
        u_texture: Handle<Image>,
        v_texture: Handle<Image>,
    ) -> Self {
        Self {
            y_texture,
            u_texture,
            v_texture,
            screen_rect: Vec4::ZERO,
        }
    }
}

impl Material for MovieMaterial {
    /// Returns the embedded movie vertex shader.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("movie_material.wesl")).with_source("embedded"),
        )
    }

    /// Returns the embedded movie fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("movie_material.wesl")).with_source("embedded"),
        )
    }

    /// Returns the blend mode used by opaque movie frames.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }

    /// Disables the prepass because movie pixels are opaque background content.
    fn enable_prepass() -> bool {
        false
    }

    /// Disables shadows because movie quads are projected screen content.
    fn enable_shadows() -> bool {
        false
    }

    /// Specializes the movie material pipeline for position and UV attributes.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        Ok(())
    }
}
