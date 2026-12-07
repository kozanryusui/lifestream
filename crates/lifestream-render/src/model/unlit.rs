//! Unlit 3D material for flat-colored and textured effect geometry.
//!
//! Scene effects such as rain, splashes, shadows and world map effects draw a
//! color multiplied by an optional texture and the mesh's vertex colors,
//! without lighting. The shader writes display values for the display-space
//! window cameras.

use super::uniform::{MODEL_ALPHA_MODE_ADDITIVE, MODEL_ALPHA_MODE_STANDARD};

use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{
        AsBindGroup, AsBindGroupShaderType, RenderPipelineDescriptor, ShaderType,
        SpecializedMeshPipelineError,
    },
    render::{render_asset::RenderAssets, texture::GpuImage},
    shader::ShaderRef,
};

/// Shader flag set when the material samples its texture.
const FLAG_TEXTURE: u32 = 1;

/// Shader flag set when the material discards fragments below its alpha cutoff.
const FLAG_MASK: u32 = 2;

/// Shader flag set when the material renders opaque and ignores alpha.
const FLAG_OPAQUE: u32 = 4;

/// Plugin that registers [`UnlitMaterial`] and its embedded shader.
pub struct UnlitMaterialPlugin;

impl Plugin for UnlitMaterialPlugin {
    /// Registers the material asset pipeline used by unlit effect geometry.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "unlit.wesl");
        app.add_plugins(MaterialPlugin::<UnlitMaterial>::default());
    }
}

/// Material that draws a color multiplied by an optional texture and vertex colors.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[uniform(0, UnlitMaterialUniform)]
#[bind_group_data(UnlitMaterialKey)]
pub struct UnlitMaterial {
    /// Color multiplied with the texture and vertex colors.
    pub base_color: Color,
    /// Texture multiplied with the color; absence draws the color alone.
    #[texture(1)]
    #[sampler(2)]
    pub base_color_texture: Option<Handle<Image>>,
    /// Composition mode; [`AlphaMode::Add`] adds the color scaled by its alpha.
    pub alpha_mode: AlphaMode,
    /// Draws both faces when true; false culls back faces.
    pub double_sided: bool,
}

impl Default for UnlitMaterial {
    /// Creates an opaque white single-sided material without a texture.
    fn default() -> Self {
        Self {
            base_color: Color::WHITE,
            base_color_texture: None,
            alpha_mode: AlphaMode::Opaque,
            double_sided: false,
        }
    }
}

/// Uniform layout of [`UnlitMaterial`] in the shader.
#[derive(Clone, Default, ShaderType)]
pub struct UnlitMaterialUniform {
    /// Color as display-space RGBA in `0.0..=1.0`.
    pub color: Vec4,
    /// Texture, mask and opaque flags.
    pub flags: u32,
    /// Alpha below which masked fragments are discarded.
    pub alpha_cutoff: f32,
    /// Additive output selector: premultiplied color with zero alpha when additive.
    pub additive: f32,
}

impl AsBindGroupShaderType<UnlitMaterialUniform> for UnlitMaterial {
    /// Converts the color to display-space RGBA and packs the composition flags.
    fn as_bind_group_shader_type(&self, _images: &RenderAssets<GpuImage>) -> UnlitMaterialUniform {
        let mut flags = 0;
        if self.base_color_texture.is_some() {
            flags |= FLAG_TEXTURE;
        }
        let mut alpha_cutoff = 0.5;
        match self.alpha_mode {
            AlphaMode::Opaque => flags |= FLAG_OPAQUE,
            AlphaMode::Mask(cutoff) => {
                flags |= FLAG_MASK;
                alpha_cutoff = cutoff;
            }
            _ => {}
        }
        let color = Srgba::from(self.base_color);
        UnlitMaterialUniform {
            color: Vec4::new(color.red, color.green, color.blue, color.alpha),
            flags,
            alpha_cutoff,
            additive: if matches!(self.alpha_mode, AlphaMode::Add) {
                MODEL_ALPHA_MODE_ADDITIVE
            } else {
                MODEL_ALPHA_MODE_STANDARD
            },
        }
    }
}

/// Material pipeline key for the face culling fixed at specialization time.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnlitMaterialKey {
    /// Face policy from [`UnlitMaterial::double_sided`].
    double_sided: bool,
}

impl From<&UnlitMaterial> for UnlitMaterialKey {
    /// Builds the pipeline key from the face policy.
    fn from(material: &UnlitMaterial) -> Self {
        Self {
            double_sided: material.double_sided,
        }
    }
}

impl Material for UnlitMaterial {
    /// Returns the material's composition mode.
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    /// Returns the embedded unlit fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("unlit.wesl"))
                .with_source("embedded"),
        )
    }

    /// Disables back-face culling for double-sided materials.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.double_sided {
            descriptor.primitive.cull_mode = None;
        }
        Ok(())
    }
}
