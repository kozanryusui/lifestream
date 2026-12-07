//! Defines model lighting and world curvature inputs for the GPU.
//!
//! Scene systems own lighting matrices and effect timing. The material shader
//! consumes the latest uniform values during each render frame.

use bevy::{prelude::*, render::render_resource::ShaderType};

/// Material alpha mode flag for standard alpha and cutout paths.
pub(super) const MODEL_ALPHA_MODE_STANDARD: f32 = 0.0;

/// Material alpha mode flag for additive blend paths.
pub(super) const MODEL_ALPHA_MODE_ADDITIVE: f32 = 1.0;

/// Texture sampling flag for untextured model meshes.
pub(super) const MODEL_TEXTURE_DISABLED: f32 = 0.0;

/// Texture sampling flag for textured model meshes.
pub(super) const MODEL_TEXTURE_ENABLED: f32 = 1.0;

/// Lighting mode flag for standard field-model lighting.
pub(super) const MODEL_LIGHTING_STANDARD: f32 = 0.0;

/// Lighting mode flag for script-provided custom lighting.
pub(super) const MODEL_LIGHTING_CUSTOM: f32 = 1.0;

/// Lighting mode flag for display colors that bypass field-model lighting.
pub(super) const MODEL_LIGHTING_UNLIT: f32 = 2.0;

/// GPU uniform data that drives model lighting and world curvature.
#[derive(ShaderType, Reflect, Debug, Clone, PartialEq)]
pub struct ModelMaterialUniform {
    /// Alpha, additive, texture, and lighting mode selectors in normalized units.
    pub params: Vec4,
    /// Static light matrix in normalized mesh-local lighting-vector space.
    pub static_matrix: Mat3,
    /// Ambient RGB term in normalized channel units.
    ///
    /// Standard lighting adds it and also uses it as the minimum; custom
    /// lighting adds it without a minimum.
    pub ambient_floor: Vec3,
    /// RGB source-color offset in signed 8-bit color-channel units.
    pub color_offset: Vec3,
    /// Target display RGB and interpolation weight in normalized units, supplied by presentation.
    pub display_mix: Vec4,
    /// Display RGB multipliers in normalized units, supplied by presentation and applied after `display_mix`.
    ///
    /// One in every lane keeps the source color.
    pub display_multiply: Vec3,
    /// Custom light vectors by row in mesh-local lighting-vector space, unit length.
    pub custom_direction: Mat3,
    /// Custom light colors with channels by row and lights by column in normalized units.
    pub custom_color: Mat3,
    /// SHINE highlight point in mesh-local source units and radius in mesh-local source units.
    pub shine_point_radius: Vec4,
    /// SHINE maximum strength, enabled flag, and reserved values in normalized units.
    pub shine_params: Vec4,
    /// World curvature cutoff in quarter-horizontal-distance units; a negative value disables bending.
    pub world_curvature_cutoff: f32,
    /// World curvature scale in quarter-horizontal-distance units; positive while bending is enabled.
    pub world_curvature_scale: f32,
    /// Whether the shader lights normals in camera view space; `1.0` enables it.
    ///
    /// View lighting rotates mesh-local normals by the mesh's world rotation and
    /// the camera's view rotation before the light matrices. Field and world
    /// models enable it; other models light mesh-local normals.
    pub view_lighting: f32,
    /// Presentation-owned displacement in normalized texture coordinates, positive U right and V down.
    pub texture_offset: Vec2,
    /// View depth where vertex colors start to darken and where they reach
    /// black, in world units of the scene. An end at or below the start
    /// disables the fade.
    pub depth_fade: Vec2,
}

impl Default for ModelMaterialUniform {
    /// Builds neutral lighting and flat presentation data for a model mesh.
    fn default() -> Self {
        Self {
            params: Vec4::new(
                1.0,
                MODEL_ALPHA_MODE_STANDARD,
                MODEL_TEXTURE_DISABLED,
                MODEL_LIGHTING_STANDARD,
            ),
            static_matrix: Mat3::IDENTITY,
            ambient_floor: Vec3::ZERO,
            color_offset: Vec3::ZERO,
            display_mix: Vec4::ZERO,
            display_multiply: Vec3::ONE,
            custom_direction: Mat3::IDENTITY,
            custom_color: Mat3::IDENTITY,
            shine_point_radius: Vec4::ZERO,
            shine_params: Vec4::ZERO,
            world_curvature_cutoff: -1.0,
            world_curvature_scale: 64.0,
            view_lighting: 0.0,
            texture_offset: Vec2::ZERO,
            depth_fade: Vec2::ZERO,
        }
    }
}

impl ModelMaterialUniform {
    /// Selects the lighting path while preserving alpha, texture and effect parameters.
    pub fn set_lighting_mode(&mut self, mode: ModelLightingMode) {
        self.params.w = match mode {
            ModelLightingMode::Standard => MODEL_LIGHTING_STANDARD,
            ModelLightingMode::Custom => MODEL_LIGHTING_CUSTOM,
            ModelLightingMode::Unlit => MODEL_LIGHTING_UNLIT,
        };
    }
}

/// Selects the shader lighting path for a field-model mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelLightingMode {
    /// Standard field-model lighting with ambient floor.
    Standard,
    /// Script-provided custom lighting without ambient floor.
    Custom,
    /// Display colors bypass field-model lighting.
    Unlit,
}
