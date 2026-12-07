//! Owns visible model material assets and runtime blend selection.
//!
//! Scene owners retain material handles. Lighting producers update instance
//! uniforms before rendering; world catalog materials start unlit.

use super::{
    pipeline::ModelMaterialKey,
    uniform::{
        ModelLightingMode, ModelMaterialUniform, MODEL_ALPHA_MODE_ADDITIVE,
        MODEL_ALPHA_MODE_STANDARD, MODEL_LIGHTING_STANDARD, MODEL_TEXTURE_DISABLED,
        MODEL_TEXTURE_ENABLED,
    },
};
use bevy::{prelude::*, render::render_resource::AsBindGroup};

/// Selects depth behavior fixed by the material pipeline.
#[derive(Reflect, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelDepth {
    /// Uses the depth behavior selected by the alpha pipeline.
    Automatic,
    /// Tests and writes depth for scene geometry regardless of blending.
    TestAndWrite,
    /// Draws geometry without testing or writing depth.
    Disabled,
    /// Draws after depth-sorted geometry without testing or writing depth.
    Overlay,
    /// Tests and writes depth, and sorts before all other blended geometry.
    ///
    /// Battle stages use it: the original draws the whole stage before any effect,
    /// so effects drawn later blend over stage geometry at every distance.
    Stage,
    /// Tests depth without writing it, and sorts after [`ModelDepth::Stage`] and
    /// before all other blended geometry.
    ///
    /// Battle shadows use it: the original draws them in the actor pass after the
    /// stage and before any effect, so effects blend over them at every distance.
    Ground,
}

/// Visible material used by model meshes.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(ModelMaterialKey)]
pub struct ModelMaterial {
    /// Shader parameters owned by the material.
    #[uniform(0)]
    pub uniform: ModelMaterialUniform,
    /// Source texture sampled in normalized UV space.
    #[texture(1)]
    #[sampler(2)]
    pub base_color_texture: Option<Handle<Image>>,
    /// Alpha pipeline used by this mesh material.
    /// Alpha-to-coverage uses a 0.5 cutout threshold when multisampling is disabled.
    pub alpha_mode: AlphaMode,
    /// Depth bias in depth-texture units for pipeline depth and phase sorting.
    pub depth_bias: f32,
    /// Depth policy supplied by scene loading, authoritative until material replacement.
    pub depth: ModelDepth,
    /// Culls back faces when true; false renders both faces.
    ///
    /// Battle stage and actor geometry cull back faces, so a camera outside the
    /// sky dome sees the arena through it.
    pub cull: bool,
    /// Subtracts the additive output from the target instead of adding it.
    ///
    /// Only meaningful with [`AlphaMode::Add`]; the target alpha stays unchanged.
    pub subtractive: bool,
    /// Draws texels with texture alpha `0.5` or more as opaque and drops the rest.
    ///
    /// Linear filtering gives the edges of transparent texels partial alpha. A
    /// cutout keeps those edge pixels from writing depth while partly transparent,
    /// which would hide farther geometry drawn later. Material alpha and vertex
    /// alpha still blend after the cutout.
    pub texture_cutout: bool,
}

impl ModelMaterial {
    /// Creates a visible model material.
    pub fn new(
        alpha_mode: AlphaMode,
        alpha: f32,
        depth_bias: f32,
        base_color_texture: Option<Handle<Image>>,
    ) -> Self {
        let additive_flag = if matches!(&alpha_mode, AlphaMode::Add) {
            MODEL_ALPHA_MODE_ADDITIVE
        } else {
            MODEL_ALPHA_MODE_STANDARD
        };
        let uniform = ModelMaterialUniform {
            params: Vec4::new(
                alpha,
                additive_flag,
                MODEL_TEXTURE_DISABLED,
                MODEL_LIGHTING_STANDARD,
            ),
            ..default()
        };

        let mut material = Self {
            uniform,
            base_color_texture: None,
            alpha_mode,
            depth_bias,
            depth: ModelDepth::Automatic,
            cull: false,
            subtractive: false,
            texture_cutout: false,
        };
        material.set_texture(base_color_texture);
        material
    }

    /// Selects a source texture and enables sampling only while a texture is present.
    pub fn set_texture(&mut self, texture: Option<Handle<Image>>) {
        self.uniform.params.z = if texture.is_some() {
            MODEL_TEXTURE_ENABLED
        } else {
            MODEL_TEXTURE_DISABLED
        };
        self.base_color_texture = texture;
    }

    /// Returns the material alpha in normalized units.
    pub fn alpha(&self) -> f32 {
        self.uniform.params.x
    }

    /// Stores the material alpha in normalized units.
    pub fn set_alpha(&mut self, alpha: f32) {
        self.uniform.params.x = alpha;
    }

    /// Stores the alpha pipeline and shader-side blend behavior for this material.
    pub fn set_alpha_mode(&mut self, alpha_mode: AlphaMode) {
        self.uniform.params.y = if matches!(&alpha_mode, AlphaMode::Add) {
            MODEL_ALPHA_MODE_ADDITIVE
        } else {
            MODEL_ALPHA_MODE_STANDARD
        };
        self.alpha_mode = alpha_mode;
    }

    /// Stores whether shader lighting uses standard, custom, or unlit display colors.
    pub fn set_lighting_mode(&mut self, mode: ModelLightingMode) {
        self.uniform.set_lighting_mode(mode);
    }
}

/// Applies uniform edits and emits an asset change only when their values differ.
/// Scene presentation calls this before asset extraction. A missing handle returns false.
pub fn update_model_uniform(
    materials: &mut Assets<ModelMaterial>,
    handle: &Handle<ModelMaterial>,
    update: impl FnOnce(&mut ModelMaterialUniform),
) -> bool {
    let Some(material) = materials.get(handle) else {
        return false;
    };
    let mut uniform = material.uniform.clone();
    update(&mut uniform);
    if uniform == material.uniform {
        return true;
    }
    let Some(mut material) = materials.get_mut(handle) else {
        return false;
    };
    material.uniform = uniform;
    true
}
