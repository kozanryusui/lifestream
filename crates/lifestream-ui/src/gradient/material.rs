//! Display-space UI gradient material registration lives here.
//!
//! Window backgrounds and ordered gradient meshes provide display-space color
//! bytes. The material keeps those vertex attributes in display space through
//! raster interpolation and writes display values to the display-space window
//! cameras.

use crate::clip::{UiClipPlugin, UI_CLIP_BUFFER};

use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    prelude::*,
    reflect::Reflect,
    render::{
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState,
            RenderPipelineDescriptor, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

/// Plugin that registers [`UiGradientMaterial`] and its embedded shader.
pub struct UiGradientMaterialPlugin;

impl Plugin for UiGradientMaterialPlugin {
    /// Registers the material asset pipeline used by display-space UI gradients.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "material.wesl");
        if !app.is_plugin_added::<UiClipPlugin>() {
            app.add_plugins(UiClipPlugin);
        }
        app.add_plugins(Material2dPlugin::<UiGradientMaterial>::default());
    }
}

/// Selects the framebuffer composition mode for a display-space UI gradient.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, Reflect)]
pub enum UiGradientBlendMode {
    /// Replaces the destination with the gradient RGB channels.
    Opaque,
    /// Blends the gradient through source alpha and inverse source alpha.
    #[default]
    Alpha,
    /// Adds the gradient through source alpha and keeps the destination color and alpha.
    Additive,
}

/// Pipeline specialization key for [`UiGradientMaterial`].
#[derive(Debug, Clone, Default, Eq, PartialEq, Hash)]
pub struct UiGradientMaterialKey {
    /// Composition mode used by the material's render pipeline.
    blend_mode: UiGradientBlendMode,
}

/// Material that renders a display-space interpolated UI gradient.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(UiGradientMaterialKey)]
pub struct UiGradientMaterial {
    /// Shader parameters owned by the material in normalized units; `x` stores background alpha in `0.0..=1.0`.
    #[uniform(0)]
    pub params: Vec4,
    /// Framebuffer composition mode selected when the material pipeline specializes.
    blend_mode: UiGradientBlendMode,
    /// Window clip rectangles selected by the mesh's clip slot.
    #[storage(16, read_only)]
    clip_rects: Handle<ShaderBuffer>,
}

impl UiGradientMaterial {
    /// Creates a window background material with the given normalized alpha.
    pub fn new(alpha: f32) -> Self {
        Self {
            params: Vec4::new(alpha, 0.0, 0.0, 0.0),
            blend_mode: UiGradientBlendMode::Alpha,
            clip_rects: UI_CLIP_BUFFER,
        }
    }

    /// Creates a UI gradient material with normalized alpha and a composition mode.
    pub fn with_blend_mode(alpha: f32, blend_mode: UiGradientBlendMode) -> Self {
        Self {
            params: Vec4::new(alpha, 0.0, 0.0, 0.0),
            blend_mode,
            clip_rects: UI_CLIP_BUFFER,
        }
    }

    /// Stores the normalized alpha used by transparent window modes.
    pub fn set_alpha(&mut self, alpha: f32) {
        self.params.x = alpha;
    }
}

impl From<&UiGradientMaterial> for UiGradientMaterialKey {
    /// Copies pipeline-affecting state from a UI gradient material.
    fn from(material: &UiGradientMaterial) -> Self {
        Self {
            blend_mode: material.blend_mode,
        }
    }
}

impl Material2d for UiGradientMaterial {
    /// Returns the embedded vertex shader that forwards the window clip slot.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded window-background fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Places replacement gradients in the opaque phase and composited gradients in the transparent phase.
    fn alpha_mode(&self) -> AlphaMode2d {
        match &self.blend_mode {
            UiGradientBlendMode::Opaque => AlphaMode2d::Opaque,
            UiGradientBlendMode::Alpha | UiGradientBlendMode::Additive => AlphaMode2d::Blend,
        }
    }

    /// Specializes the framebuffer blend state for this material's gradient family.
    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        if matches!(&key.bind_group_data.blend_mode, UiGradientBlendMode::Opaque) {
            fragment.shader_defs.push("UI_GRADIENT_OPAQUE".into());
        }
        let Some(target) = fragment.targets.get_mut(0).and_then(Option::as_mut) else {
            return Ok(());
        };
        target.blend = match &key.bind_group_data.blend_mode {
            UiGradientBlendMode::Opaque => None,
            UiGradientBlendMode::Alpha => Some(BlendState::ALPHA_BLENDING),
            // Additive light keeps the target alpha, so the UI layer stays as transparent
            // over the scene as the content below it.
            UiGradientBlendMode::Additive => Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            }),
        };
        Ok(())
    }
}
