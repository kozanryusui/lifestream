//! Registers the visible model shader and specializes rigid or skinned meshes.
//!
//! Vertex colors remain in display space through interpolation, and fragment
//! output stays in display space for the display-space window cameras. Depth bias is fixed in each material pipeline.

use super::{
    material::{ModelDepth, ModelMaterial},
    unlit::UnlitMaterialPlugin,
};
use bevy::{
    asset::{embedded_asset, AssetPath},
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{
        BlendComponent, BlendFactor, BlendOperation, BlendState, CompareFunction, Face,
        RenderPipelineDescriptor, SpecializedMeshPipelineError, VertexFormat,
    },
    shader::ShaderRef,
};

/// Vertex attribute that stores the mesh-local triangle center for SHINE.
pub const MODEL_ATTRIBUTE_SHINE_CENTER: MeshVertexAttribute = MeshVertexAttribute::new(
    "Model_ShineCenter",
    Mesh::FIRST_AVAILABLE_CUSTOM_ATTRIBUTE,
    VertexFormat::Float32x3,
);

/// Vertex attribute that stores the mesh-local triangle normal for SHINE.
pub const MODEL_ATTRIBUTE_SHINE_NORMAL: MeshVertexAttribute = MeshVertexAttribute::new(
    "Model_ShineNormal",
    Mesh::FIRST_AVAILABLE_CUSTOM_ATTRIBUTE + 1,
    VertexFormat::Float32x3,
);

/// Transparent sort offset for [`ModelDepth::Stage`] in view-depth units, beyond any scene distance.
const STAGE_SORT_BIAS: f32 = 1.0e7;

/// Plugin that registers [`ModelMaterial`], its embedded shader and [`UnlitMaterialPlugin`].
pub struct ModelMaterialPlugin;

impl Plugin for ModelMaterialPlugin {
    /// Registers the material asset pipeline used by model meshes.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "model_material.wesl");
        app.add_plugins(MaterialPlugin::<ModelMaterial>::default());
        if !app.is_plugin_added::<UnlitMaterialPlugin>() {
            app.add_plugins(UnlitMaterialPlugin);
        }
    }
}

/// Material pipeline key for render states that are fixed at specialization time.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ModelMaterialKey {
    /// Depth bias in integer depth-texture units for [`RenderPipelineDescriptor`].
    depth_bias: i32,
    /// Scene depth policy applied after the alpha pipeline defaults.
    depth: ModelDepth,
    /// Back-face culling policy from [`ModelMaterial::cull`].
    cull: bool,
    /// Reverse-subtract blending from [`ModelMaterial::subtractive`].
    subtractive: bool,
    /// Texture alpha cutout from [`ModelMaterial::texture_cutout`].
    texture_cutout: bool,
}

impl From<&ModelMaterial> for ModelMaterialKey {
    /// Builds the material pipeline key from fixed render-state fields.
    fn from(material: &ModelMaterial) -> Self {
        Self {
            depth_bias: material.depth_bias as i32,
            depth: material.depth,
            cull: material.cull,
            subtractive: material.subtractive,
            texture_cutout: material.texture_cutout,
        }
    }
}

impl Material for ModelMaterial {
    /// Returns the alpha pipeline used by this mesh material.
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    /// Returns the transparent sorting bias, placing overlays after and stages and ground meshes before scene geometry.
    fn depth_bias(&self) -> f32 {
        match self.depth {
            // Transparent sorting increases toward the camera, so overlays occupy its final
            // entries. Their own bias orders them among themselves; a finite key keeps
            // that order from tying.
            ModelDepth::Overlay => STAGE_SORT_BIAS + self.depth_bias,
            // A bias far beyond any view distance keeps stage meshes in distance order among
            // themselves while they all sort before other blended geometry.
            ModelDepth::Stage => self.depth_bias - STAGE_SORT_BIAS,
            // Half the stage offset still lies beyond any view distance, so ground
            // meshes sort between the stage and the remaining blended geometry.
            ModelDepth::Ground => self.depth_bias - STAGE_SORT_BIAS / 2.0,
            _ => self.depth_bias,
        }
    }

    /// Returns the embedded model vertex shader.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("model_material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Returns the embedded model fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!("model_material.wesl"))
                .with_source("embedded"),
        )
    }

    /// Selects rigid or skinned attributes and applies overlay depth bias.
    ///
    /// Model polygons cull back faces only when the material requests it. SHINE inputs are required
    /// only when the mesh provides the triangle-center attribute.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = key.bind_group_data.cull.then_some(Face::Back);
        if key.bind_group_data.subtractive {
            if let Some(target) = descriptor
                .fragment
                .as_mut()
                .and_then(|fragment| fragment.targets.get_mut(0))
                .and_then(Option::as_mut)
            {
                // The additive output is subtracted from the target; its alpha stays.
                target.blend = Some(BlendState {
                    color: BlendComponent {
                        src_factor: BlendFactor::One,
                        dst_factor: BlendFactor::One,
                        operation: BlendOperation::ReverseSubtract,
                    },
                    alpha: BlendComponent {
                        src_factor: BlendFactor::Zero,
                        dst_factor: BlendFactor::One,
                        operation: BlendOperation::Add,
                    },
                });
            }
        }
        if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
            depth_stencil.bias.constant = key.bind_group_data.depth_bias;
            match key.bind_group_data.depth {
                ModelDepth::Automatic => {}
                ModelDepth::Ground => depth_stencil.depth_write_enabled = Some(false),
                ModelDepth::TestAndWrite | ModelDepth::Stage => {
                    depth_stencil.depth_write_enabled = Some(true)
                }
                ModelDepth::Disabled | ModelDepth::Overlay => {
                    depth_stencil.depth_compare = Some(CompareFunction::Always);
                    depth_stencil.depth_write_enabled = Some(false);
                }
            }
        }
        if key.bind_group_data.texture_cutout {
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("MODEL_TEXTURE_CUTOUT".into());
            }
        }
        let mut attributes = vec![
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(5),
        ];
        if layout.0.contains(MODEL_ATTRIBUTE_SHINE_CENTER) {
            attributes.push(MODEL_ATTRIBUTE_SHINE_CENTER.at_shader_location(8));
            attributes.push(MODEL_ATTRIBUTE_SHINE_NORMAL.at_shader_location(9));
            descriptor.vertex.shader_defs.push("MODEL_SHINE".into());
        }
        if layout.0.contains(Mesh::ATTRIBUTE_JOINT_INDEX) {
            attributes.push(Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(6));
            attributes.push(Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(7));
        }
        if layout.0.contains(Mesh::ATTRIBUTE_UV_0) {
            attributes.push(Mesh::ATTRIBUTE_UV_0.at_shader_location(2));
        }
        let vertex_layout = layout.0.get_layout(&attributes)?;
        descriptor.vertex.buffers = vec![vertex_layout];
        Ok(())
    }

    /// Returns whether models participate in shadow-map rendering.
    fn enable_shadows() -> bool {
        false
    }
}
