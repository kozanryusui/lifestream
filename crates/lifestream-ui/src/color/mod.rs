//! Flat-colored and textured UI material with window clipping.
//!
//! Window borders, sprites, cursors, solid rectangles and fade quads use
//! [`UiColorMaterial`]. It multiplies a color with an optional texture and the
//! mesh's vertex colors, and discards fragments outside the window clip
//! rectangle selected by the mesh's clip slot. Additive materials add the
//! color to the target, subtractive materials subtract it; both keep the
//! target alpha.

use crate::clip::{UiClipPlugin, UI_CLIP_BUFFER};

use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    prelude::*,
    reflect::Reflect,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, AsBindGroupShaderType, BlendComponent, BlendFactor, BlendOperation,
            BlendState, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
        texture::GpuImage,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

/// Shader flag set when the material samples its texture.
const FLAG_TEXTURE: u32 = 1;

/// Shader flag set when the material renders opaque and ignores alpha.
const FLAG_OPAQUE: u32 = 2;

/// Shader flag set when the material discards fragments below its alpha cutoff.
const FLAG_MASK: u32 = 4;

/// Shader flag set when the material discards fragments outside its clip rectangle.
const FLAG_CLIP: u32 = 8;

/// Plugin that registers [`UiColorMaterial`] and its embedded shader.
pub struct UiColorMaterialPlugin;

impl Plugin for UiColorMaterialPlugin {
    /// Registers the material asset pipeline used by colored and textured UI quads.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "material.wesl");
        if !app.is_plugin_added::<UiClipPlugin>() {
            app.add_plugins(UiClipPlugin);
        }
        app.add_plugins(Material2dPlugin::<UiColorMaterial>::default());
    }
}

/// Material that draws a color multiplied by an optional texture.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[uniform(0, UiColorMaterialUniform)]
#[bind_group_data(UiColorMaterialKey)]
pub struct UiColorMaterial {
    /// Color multiplied with the texture and vertex colors.
    pub color: Color,
    /// Composition mode.
    pub alpha_mode: AlphaMode2d,
    /// Texture multiplied with the color; absence draws the color alone.
    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,
    /// Whether the output adds to the target color (`GL_ONE, GL_ONE`) instead
    /// of composing through [`Self::alpha_mode`]; the target alpha stays.
    pub additive: bool,
    /// Whether an additive output is subtracted from the target color instead.
    pub subtractive: bool,
    /// Left, right, bottom and top boundaries in logical world coordinates that
    /// the material draws inside; absence draws everywhere.
    pub clip_rect: Option<Vec4>,
    /// Window clip rectangles selected by the mesh's clip slot.
    ///
    /// [`Default`] supplies [`UI_CLIP_BUFFER`]; another buffer disables window clipping.
    #[storage(16, read_only)]
    pub clip_rects: Handle<ShaderBuffer>,
}

impl Default for UiColorMaterial {
    /// Creates a blended white material without a texture.
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            alpha_mode: AlphaMode2d::Blend,
            texture: None,
            additive: false,
            subtractive: false,
            clip_rect: None,
            clip_rects: UI_CLIP_BUFFER,
        }
    }
}

impl From<Color> for UiColorMaterial {
    /// Creates an untextured material that blends only when the color is translucent.
    fn from(color: Color) -> Self {
        Self {
            color,
            alpha_mode: if color.alpha() < 1.0 {
                AlphaMode2d::Blend
            } else {
                AlphaMode2d::Opaque
            },
            ..default()
        }
    }
}

/// Pipeline specialization key for [`UiColorMaterial`].
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub struct UiColorMaterialKey {
    /// Whether the pipeline adds the output to the target.
    additive: bool,
    /// Whether that pipeline subtracts the output instead.
    subtractive: bool,
}

impl From<&UiColorMaterial> for UiColorMaterialKey {
    /// Copies the pipeline-affecting state of a material.
    fn from(material: &UiColorMaterial) -> Self {
        Self {
            additive: material.additive,
            subtractive: material.subtractive,
        }
    }
}

/// Uniform layout of [`UiColorMaterial`] in the shader.
#[derive(Clone, Default, ShaderType)]
pub struct UiColorMaterialUniform {
    /// Linear RGBA color.
    pub color: Vec4,
    /// Texture, opaque and mask flags.
    pub flags: u32,
    /// Alpha below which masked fragments are discarded.
    pub alpha_cutoff: f32,
    /// Left, right, bottom and top boundaries when the clip flag is set.
    pub clip_rect: Vec4,
}

impl AsBindGroupShaderType<UiColorMaterialUniform> for UiColorMaterial {
    /// Converts the color to linear RGBA and packs the composition flags.
    fn as_bind_group_shader_type(
        &self,
        _images: &RenderAssets<GpuImage>,
    ) -> UiColorMaterialUniform {
        let mut flags = 0;
        if self.texture.is_some() {
            flags |= FLAG_TEXTURE;
        }
        let mut alpha_cutoff = 0.5;
        match self.alpha_mode {
            AlphaMode2d::Opaque => flags |= FLAG_OPAQUE,
            AlphaMode2d::Mask(cutoff) => {
                flags |= FLAG_MASK;
                alpha_cutoff = cutoff;
            }
            AlphaMode2d::Blend => {}
        }
        if self.clip_rect.is_some() {
            flags |= FLAG_CLIP;
        }
        UiColorMaterialUniform {
            color: LinearRgba::from(self.color).to_vec4(),
            flags,
            alpha_cutoff,
            clip_rect: self.clip_rect.unwrap_or(Vec4::ZERO),
        }
    }
}

impl Material2d for UiColorMaterial {
    /// Returns the embedded vertex shader that forwards the window clip slot.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded color fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the material's composition mode; additive materials draw in
    /// the transparent phase.
    fn alpha_mode(&self) -> AlphaMode2d {
        if self.additive {
            AlphaMode2d::Blend
        } else {
            self.alpha_mode
        }
    }

    /// Replaces the blend state of additive materials.
    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if !key.bind_group_data.additive {
            return Ok(());
        }
        let Some(target) = descriptor
            .fragment
            .as_mut()
            .and_then(|fragment| fragment.targets.get_mut(0))
            .and_then(Option::as_mut)
        else {
            return Ok(());
        };
        target.blend = Some(BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: if key.bind_group_data.subtractive {
                    BlendOperation::ReverseSubtract
                } else {
                    BlendOperation::Add
                },
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
        });
        Ok(())
    }
}
