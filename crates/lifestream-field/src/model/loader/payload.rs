//! Converted mesh buffers retain source joint indices until hierarchy spawning.

use bevy::prelude::*;

/// Stores a field-model mesh payload before Bevy mesh and material assets are created.
pub(super) struct FieldModelMesh {
    /// HRC joint index that owns this mesh's skinned vertices.
    pub(super) joint_index: usize,
    /// Material path and texture metadata for the mesh.
    pub(super) mesh_type: FieldModelMeshType,
    /// Indexed triangle mesh in Bevy model-local units, including skin and SHINE attributes.
    pub(super) mesh: Mesh,
    /// Source vertex colors in display-space RGBA byte units.
    pub(super) source_colors: Vec<[u8; 4]>,
    /// Source vertex positions in Bevy mesh-local axis space for shine effects.
    pub(super) source_positions: Vec<Vec3>,
    /// Model vertex index of each mesh vertex, counted over the model's
    /// parts in HRC order and each part's P-file vertices.
    pub(super) model_vertex_indices: Vec<usize>,
    /// Eye material slot index, when this mesh has an eye material.
    pub(super) eye_slot_index: Option<usize>,
}

/// Selects the material construction path for a field-model mesh.
pub(super) enum FieldModelMeshType {
    /// Uses vertex colors without a texture.
    Colored,
    /// Uses a TEX image and UV coordinates.
    Textured {
        /// Index into the model texture list built from loaded RSD files.
        texture_index: usize,
        /// Bevy alpha mode selected from the P material blend mode.
        alpha_mode: AlphaMode,
        /// Material alpha or additive intensity in normalized units.
        material_alpha: f32,
        /// Depth bias in wgpu constant units applied during depth tests.
        depth_bias: f32,
    },
}
