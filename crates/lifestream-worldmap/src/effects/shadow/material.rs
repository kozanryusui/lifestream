//! Draws ground shadow quads at the depth of their nearest corner.
//!
//! The quads are flat and do not follow the terrain triangles beneath them, so
//! the shader gives every vertex the depth of the nearest corner. Depth testing
//! then lets the whole quad draw over the surface it covers, while models in
//! front still hide it.

use crate::render::WorldBlend;

use bevy::{
    asset::{embedded_asset, embedded_path, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

/// Registers the shadow material and its embedded shader at startup.
pub(crate) struct WorldShadowMaterialPlugin;

impl Plugin for WorldShadowMaterialPlugin {
    /// Embeds the shadow shader and adds the material pipeline.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shadow.wesl");
        app.add_plugins(MaterialPlugin::<WorldShadowMaterial>::default());
    }
}

/// Supplies the shadow tint.
#[derive(ShaderType, Reflect, Debug, Clone, Copy)]
pub(crate) struct WorldShadowUniform {
    /// Display-space RGBA tint multiplied with the atlas texel.
    pub color: Vec4,
}

/// Samples the shadow atlas with a tint and half blending.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct WorldShadowMaterial {
    /// Tint uploaded at load.
    #[uniform(0)]
    pub uniform: WorldShadowUniform,
    /// Shadow atlas image.
    #[texture(1)]
    #[sampler(2)]
    pub image: Handle<Image>,
}

impl Material for WorldShadowMaterial {
    /// Blends the shadow over the scene without writing depth.
    fn alpha_mode(&self) -> AlphaMode {
        WorldBlend::Half.alpha_mode()
    }

    /// Returns the embedded shadow vertex shader.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("shadow.wesl")).with_source("embedded"),
        )
    }

    /// Returns the embedded shadow fragment shader.
    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    /// Binds position and atlas UV and draws both faces.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?];
        descriptor.primitive.cull_mode = None;
        Ok(())
    }

    /// Excludes shadow quads from Bevy shadow-map passes.
    fn enable_shadows() -> bool {
        false
    }
}
