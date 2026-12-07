//! Draws the surface gradient and artwork with their distinct blend states.
//!
//! Gradient vertices interpolate display-space colors before conversion to
//! linear output. Cloud and Meteor textures add through source alpha, matching
//! their world render stream without darkening the sky beneath them.
//! Glacier snow uses the artwork mode with a moving texture window.

use crate::render::WorldBlend;

use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

/// Registers the scene-owned sky material and its embedded shader.
pub(crate) struct SkyMaterialPlugin;

impl Plugin for SkyMaterialPlugin {
    /// Registers material pipelines when the world plugin starts.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "material.wesl");
        app.add_plugins(Material2dPlugin::<SkyMaterial>::default());
    }
}

/// Selects opaque gradient or additive artwork submission.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Reflect)]
pub(crate) enum SkyMaterialMode {
    /// Replaces cleared sky pixels with interpolated endpoint colors.
    Gradient,
    /// Adds cloud or Meteor texels through source alpha.
    Artwork,
}

/// Selects the blend pipeline for a sky material.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub(crate) struct SkyMaterialKey {
    /// Composition mode selected by the sky primitive.
    mode: SkyMaterialMode,
}

/// Supplies a texture and modulation color to a sky primitive.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(SkyMaterialKey)]
pub(crate) struct SkyMaterial {
    /// Normalized RGBA modulation; artwork alpha multiplies texture alpha.
    #[uniform(0)]
    pub tint: Vec4,
    /// Texture window as `(u, v, width, height)` in normalized texture units.
    ///
    /// The mesh UVs `0..=1` map onto this window; a window beyond `0..=1`
    /// repeats the image when its sampler repeats. Sky primitives use
    /// `(0, 0, 1, 1)`.
    #[uniform(3)]
    pub uv_rect: Vec4,
    /// Scene-owned image; gradient primitives bind a white image.
    #[texture(1)]
    #[sampler(2)]
    pub image: Handle<Image>,
    /// Render stream selected when the material is created.
    pub mode: SkyMaterialMode,
}

impl From<&SkyMaterial> for SkyMaterialKey {
    /// Copies the pipeline-affecting mode from a material.
    fn from(material: &SkyMaterial) -> Self {
        Self {
            mode: material.mode,
        }
    }
}

impl Material2d for SkyMaterial {
    /// Selects the embedded sky fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Places gradient and artwork in their matching 2D render phases.
    fn alpha_mode(&self) -> AlphaMode2d {
        match self.mode {
            SkyMaterialMode::Gradient => AlphaMode2d::Opaque,
            SkyMaterialMode::Artwork => AlphaMode2d::Blend,
        }
    }

    /// Converts gradient bytes in the shader and adds artwork through source alpha.
    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        if key.bind_group_data.mode == SkyMaterialMode::Gradient {
            fragment.shader_defs.push("SKY_GRADIENT".into());
        }
        let Some(target) = fragment.targets.get_mut(0).and_then(Option::as_mut) else {
            return Ok(());
        };
        target.blend = match key.bind_group_data.mode {
            SkyMaterialMode::Gradient => WorldBlend::Opaque.blend_state(),
            SkyMaterialMode::Artwork => WorldBlend::Additive.blend_state(),
        };
        Ok(())
    }
}
