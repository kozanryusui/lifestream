//! Shades terrain vertices through the world camera on the GPU.
//!
//! Each texture slot owns a material. Bevy supplies camera and placement
//! transforms; the material supplies curvature, terrain light, fog family, and
//! animated texture scale. Physical terrain remains unbent in the scene owner.

use super::WorldBlend;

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

/// Registers the terrain material and its embedded vertex and fragment shader.
pub(crate) struct WorldTerrainMaterialPlugin;

impl Plugin for WorldTerrainMaterialPlugin {
    /// Registers the terrain material pipeline when the world plugin starts.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "terrain.wesl");
        app.add_plugins(MaterialPlugin::<WorldTerrainMaterial>::default());
    }
}

/// Supplies per-slot frame scale and per-scene presentation values.
#[derive(ShaderType, Reflect, Debug, Clone)]
pub(crate) struct WorldTerrainUniform {
    /// Curvature cutoff in quarter-horizontal-distance units; negative disables bending.
    pub curvature_cutoff: f32,
    /// Curvature scale in quarter-horizontal-distance units; positive.
    pub curvature_scale: f32,
    /// Underwater shading flag supplied by the terrain family in normalized units.
    pub underwater: f32,
    /// Normalized RGB terrain light in native channel order; W is unused.
    pub light: Vec4,
    /// Reciprocal frame width and height for texel UVs; Z and W are unused.
    pub uv_scale: Vec4,
}

/// Samples a terrain frame after vertex curvature, directional light, and fog.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct WorldTerrainMaterial {
    /// Scene and frame parameters uploaded when their source values change.
    #[uniform(0)]
    pub uniform: WorldTerrainUniform,
    /// Animated terrain image selected by the texture-slot clock.
    #[texture(1)]
    #[sampler(2)]
    pub image: Handle<Image>,
}

impl Material for WorldTerrainMaterial {
    /// Keeps transparent terrain texels from writing color or depth.
    fn alpha_mode(&self) -> AlphaMode {
        WorldBlend::Opaque.alpha_mode()
    }

    /// Returns the embedded world terrain vertex shader.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("terrain.wesl")).with_source("embedded"),
        )
    }

    /// Returns the embedded world terrain fragment shader.
    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    /// Binds world position, shading normal, and texel UV to the terrain shader.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
        ])?];
        Ok(())
    }

    /// Excludes terrain from unrelated Bevy shadow-map passes.
    fn enable_shadows() -> bool {
        false
    }
}
