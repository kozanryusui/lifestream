//! Fullscreen 2D material driving the fade overlay.
//!
//! Each [`FadeOverlayMaterial`] instance carries an RGBA color and the
//! covered viewport region in a uniform plus a blend-mode tag selected at material creation. The blend
//! mode chooses between standard alpha blending, additive blending, and
//! multiply blending via the [`Material2d::specialize`] hook, so three
//! material instances on sibling overlay entities cover all fade families
//! without per-frame material handle juggling.

use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::MeshVertexBufferLayoutRef,
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState,
        RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

/// Plugin that registers the fade overlay material asset and pipeline.
pub(crate) struct FadeOverlayMaterialPlugin;

impl Plugin for FadeOverlayMaterialPlugin {
    /// Registers the fade material and its embedded shader.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fade_overlay.wesl");
        app.add_plugins(Material2dPlugin::<FadeOverlayMaterial>::default());
    }
}

/// Covers the whole camera viewport as a [`FadeOverlayMaterial::region`].
pub const FULL_REGION: Vec4 = Vec4::new(-1.0, -1.0, 1.0, 1.0);

/// Blend pipeline variant selected for one fade overlay entity.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, Reflect)]
pub enum FadeOverlayBlendMode {
    /// Standard alpha blending: `dst*(1-src.a) + src*src.a`.
    #[default]
    Alpha,
    /// Additive blending: `dst + src`. The CPU side pre-multiplies the
    /// overlay color by the desired intensity before writing the uniform.
    Additive,
    /// Multiply blending: `dst * src`. Approximates FF7's PSX global
    /// scene tint that scales every background and model vertex by a
    /// shared RGB multiplier. Used by the Lifestream color-lerp type-12
    /// path to darken the scene from a fullscreen quad. The CPU writes
    /// the RGB multiplier directly into the material uniform (`1.0`
    /// means "no change") and the alpha channel is ignored.
    Multiply,
}

/// Specialization key carrying just the blend variant. The fragment
/// shader is identical between variants; only the pipeline blend state
/// differs.
#[derive(Debug, Clone, Default, Eq, PartialEq, Hash)]
pub struct FadeOverlayMaterialKey {
    /// Framebuffer blend mode selected by the fade material.
    pub(super) blend_mode: FadeOverlayBlendMode,
}

/// Material backing one fullscreen fade overlay quad.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(FadeOverlayMaterialKey)]
pub struct FadeOverlayMaterial {
    /// RGBA color emitted by the fragment shader. The alpha channel is
    /// the source alpha for the alpha-blend pipeline; for the additive
    /// pipeline the RGB channels are expected to be pre-multiplied by the
    /// desired intensity and the alpha channel is ignored; for the
    /// multiply pipeline the RGB channels are the per-channel multiplier
    /// applied to the destination (`1.0` means "no change") and the
    /// alpha channel is ignored.
    #[uniform(0)]
    pub color: Vec4,
    /// Covered part of the camera viewport in normalized device coordinates:
    /// minimum X and Y, then maximum X and Y. `(-1, -1, 1, 1)` covers the
    /// whole viewport ([`FULL_REGION`]).
    #[uniform(0)]
    pub region: Vec4,
    /// Blend pipeline variant for this material instance.
    pub blend_mode: FadeOverlayBlendMode,
}

impl From<&FadeOverlayMaterial> for FadeOverlayMaterialKey {
    /// Selects the material's framebuffer blend mode.
    fn from(material: &FadeOverlayMaterial) -> Self {
        Self {
            blend_mode: material.blend_mode,
        }
    }
}

impl Material2d for FadeOverlayMaterial {
    /// Returns the embedded fullscreen vertex shader.
    fn vertex_shader() -> ShaderRef {
        // The overlay's vertex stage bypasses the camera projection and
        // emits NDC corners directly so the overlay always fills the
        // camera viewport.
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("fade_overlay.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded fade color shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("fade_overlay.wesl"))
                .with_source("embedded"),
        )
    }

    /// Places fade overlays in the transparent draw phase.
    fn alpha_mode(&self) -> AlphaMode2d {
        // Both pipeline variants need the transparent draw phase; the
        // exact blend operation is overridden by `specialize` below.
        AlphaMode2d::Blend
    }

    /// Selects the blend state for the overlay's composition mode.
    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        let Some(target) = fragment.targets.get_mut(0).and_then(Option::as_mut) else {
            return Ok(());
        };

        target.blend = Some(match key.bind_group_data.blend_mode {
            // Standard alpha blend: dst*(1-srcA) + src*srcA. Bevy's
            // default for AlphaMode2d::Blend already covers this, but we
            // set it explicitly so both variants live in one place.
            FadeOverlayBlendMode::Alpha => BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent::OVER,
            },
            // Additive blend: dst + src. The shader writes
            // pre-multiplied RGB, so src_factor is One.
            FadeOverlayBlendMode::Additive => BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent::OVER,
            },
            // Multiply blend: dst * src. The destination color is
            // scaled per-channel by the source RGB with no additive
            // term. The destination alpha is preserved so the overlay
            // does not perturb the framebuffer alpha for downstream
            // passes.
            FadeOverlayBlendMode::Multiply => BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::Dst,
                    dst_factor: BlendFactor::Zero,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            },
        });

        Ok(())
    }
}
