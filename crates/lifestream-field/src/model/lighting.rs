//! GPU lighting state updates for field character models.
//!
//! Field models use per-object light definitions from FLD section 2. The
//! field-model renderer uploads those lights with each renderable mesh's
//! current transform basis before draw submission. The material shader applies
//! lighting per vertex because field lights are selective per model and do not
//! map to Bevy scene lights.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::FieldPostUpdate;
use crate::{entity::FieldEntity, field_running, quirks, FieldPhase};
use crate::{FieldApply, FieldApplySystems};
use lifestream_render::model::update_model_uniform;

use bevy::{ecs::message::MessageReader, mesh::VertexAttributeValues, prelude::*};
use lifestream_formats::common::geometry::VectorI16;
use lifestream_formats::fld::{ModelColor, ModelData};
use lifestream_vm_field::{
    EntityCompletionKind, KawaiCommand, KawaiLightMatrix as ScriptLightMatrix,
    KawaiLightMatrixCommand as ScriptLightMatrixCommand, KawaiRgbOffset,
};
use log::warn;

use super::{
    material::{FieldModelLightingMode, FieldModelMaterial},
    shine::{FieldModelShine, FieldModelShineGroups},
    FieldModelMeshEntities, FieldModelRenderSystems,
};

/// Root field-model lighting state uploaded to visible model materials.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldModelLightState {
    /// Unitless RGB light matrix in field-model lighting-vector space.
    ///
    /// Actor facing, animation joints, Bevy mesh-orientation correction, and
    /// field camera orientation stay outside this value.
    static_matrix: Mat3,
    /// Ambient RGB coefficients from FLD section 2 model color bytes.
    ///
    /// The standard field-model path adds this value to positive directional
    /// lighting and also uses it as the minimum channel coefficient.
    ambient_floor: Vec3,
    /// Current RGB source-color offset in signed 8-bit color-channel units.
    color_offset: Vec3,
    /// Custom light vectors by row in Bevy mesh-local axes, unit length.
    custom_direction: Mat3,
    /// Custom light colors with channels by row and lights by column, where
    /// `1.0` is full intensity.
    custom_color: Mat3,
    /// Custom ambient RGB coefficients, added to the directional lighting.
    custom_ambient: Vec3,
    /// Whether the custom matrices affect the next lighting upload.
    custom_active: bool,
    /// Whether custom lighting remains active after the next lighting upload.
    custom_persistent: bool,
    /// Runtime SHINE state that exports material-aligned highlight uniforms.
    shine: FieldModelShine,
    /// Whether the model draws its vertex colors without lighting, latched at load.
    unlit: bool,
}

impl FieldModelLightState {
    /// Builds the field-model light state from FLD model metadata.
    pub(super) fn from_model(
        field_name: &str,
        model_index: usize,
        model: &ModelData,
    ) -> Option<Self> {
        let [light_0, light_1, light_2] = model.lights.as_slice() else {
            return None;
        };

        let direction_0 = light_direction_to_bevy_mesh_space(&light_0.position);
        let direction_1 = light_direction_to_bevy_mesh_space(&light_1.position);
        let direction_2 = light_direction_to_bevy_mesh_space(&light_2.position);
        let direction_matrix = Mat3::from_cols(
            Vec3::new(direction_0.x, direction_1.x, direction_2.x),
            Vec3::new(direction_0.y, direction_1.y, direction_2.y),
            Vec3::new(direction_0.z, direction_1.z, direction_2.z),
        );

        let color_matrix = Mat3::from_cols(
            model_color_to_vec3(&light_0.color),
            model_color_to_vec3(&light_1.color),
            model_color_to_vec3(&light_2.color),
        );

        let ambient_floor = if quirks::farm::uses_chocobo_ambient_floor(field_name, model_index) {
            quirks::farm::ambient_floor_for_chocobo(model_index)
        } else {
            model_color_to_vec3(&model.ambient_color)
        };

        Some(Self {
            static_matrix: color_matrix * direction_matrix,
            ambient_floor,
            color_offset: Vec3::ZERO,
            custom_direction: Mat3::IDENTITY,
            custom_color: Mat3::IDENTITY,
            custom_ambient: Vec3::ZERO,
            custom_active: false,
            custom_persistent: false,
            shine: FieldModelShine::default(),
            unlit: quirks::ujunon1::model_is_unlit(field_name, model_index),
        })
    }

    /// Stores the shader RGB source-color offset from script-facing channel units.
    pub(super) fn set_color_offset(&mut self, offset: &KawaiRgbOffset) {
        self.color_offset = Vec3::new(
            f32::from(offset.red),
            f32::from(offset.green),
            f32::from(offset.blue),
        );
    }

    /// Stores one-shot custom-lighting matrices for the next lighting upload.
    fn apply_custom_light_once(&mut self, matrix: &ScriptLightMatrix) {
        self.custom_direction = custom_light_direction_matrix(matrix);
        self.custom_color = custom_light_color_matrix(matrix);
        self.custom_ambient = custom_light_ambient(matrix);
        self.custom_active = true;
        self.custom_persistent = false;
    }

    /// Stores persistent custom-lighting matrices without activating them.
    fn setup_persistent_custom_light(&mut self, matrix: &ScriptLightMatrix) {
        self.custom_direction = custom_light_direction_matrix(matrix);
        self.custom_color = custom_light_color_matrix(matrix);
        self.custom_ambient = custom_light_ambient(matrix);
        self.custom_active = false;
        self.custom_persistent = true;
    }

    /// Activates stored persistent custom-lighting matrices.
    fn step_persistent_custom_light(&mut self) -> bool {
        if !self.custom_persistent {
            return false;
        }

        self.custom_active = true;
        true
    }

    /// Clears custom-lighting matrices to the neutral shader values.
    fn clear_custom_light(&mut self) {
        self.custom_direction = Mat3::IDENTITY;
        self.custom_color = Mat3::IDENTITY;
        self.custom_ambient = Vec3::ZERO;
        self.custom_active = false;
        self.custom_persistent = false;
    }

    /// Clears one-shot custom lighting after the render upload consumes it.
    fn clear_transient_custom_light(&mut self) {
        if self.custom_active && !self.custom_persistent {
            self.clear_custom_light();
        }
    }

    /// Starts SHINE with presets selected from the model render-object groups.
    pub(super) fn initialize_shine(&mut self, groups: &FieldModelShineGroups) {
        self.shine = FieldModelShine::from_groups(groups);
    }

    /// Starts SHINE when no active SHINE state is present.
    pub(super) fn step_shine(&mut self, groups: &FieldModelShineGroups) {
        if !self.shine.active() {
            self.initialize_shine(groups);
        }
    }

    /// Clears SHINE state to neutral material values.
    pub(super) fn reset_shine(&mut self) {
        self.shine = FieldModelShine::default();
    }

    /// Advances SHINE timing by render-frame seconds.
    pub(super) fn advance_shine(&mut self, delta_seconds: f32) {
        self.shine.advance(delta_seconds);
    }

    /// Clears script-owned lighting effects to neutral material values.
    pub(super) fn reset_kawai_effects(&mut self) {
        self.color_offset = Vec3::ZERO;
        self.clear_custom_light();
        self.reset_shine();
    }
}

/// Converts a FLD model color into normalized RGB channel units.
fn model_color_to_vec3(color: &ModelColor) -> Vec3 {
    Vec3::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
    )
}

/// Converts a FLD light vector into the Bevy mesh-local space used by stored normals.
fn light_direction_to_bevy_mesh_space(vector: &VectorI16) -> Vec3 {
    // Stored mesh normals use the loader's native field-model to Bevy-local
    // conversion (x, -y, -z). The field runtime first negates raw light
    // components, then applies its fixed model basis: x, z, -y. Convert the
    // lighting-space vector into the same mesh-local basis before the active
    // render basis is applied.
    Vec3::new(
        -f32::from(vector.x) / 4096.0,
        f32::from(vector.z) / 4096.0,
        -f32::from(vector.y) / 4096.0,
    )
}

/// Source vertex data and material handle used for field-model render updates.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldModelLightMesh {
    /// Joint entity whose propagated rotation provides the render basis.
    pub(crate) joint: Entity,
    /// Mesh asset whose [`Mesh::ATTRIBUTE_COLOR`] stores source display colors.
    pub(crate) mesh: Handle<Mesh>,
    /// Material asset whose shader uniform stores current lighting state.
    pub(crate) material: Handle<FieldModelMaterial>,
    /// Original source vertex colors in RGBA byte units.
    pub(crate) source_colors: Vec<[u8; 4]>,
    /// Original source positions in Bevy mesh-local axis space.
    pub(crate) source_positions: Vec<Vec3>,
    /// Model vertex index of each vertex, counted over the model's parts in
    /// HRC order and each part's P-file vertices.
    pub(crate) model_vertex_indices: Vec<usize>,
    /// Mesh-local shallow-water color state in display-space RGBA byte units.
    pub(crate) water_splash_colors: FieldModelWaterSplashColorState,
    /// Whether the previous lighting upload wrote shallow-water colors to [`Mesh::ATTRIBUTE_COLOR`].
    water_splash_was_active: bool,
}

impl FieldModelLightMesh {
    /// Builds a light mesh from source render data.
    pub(crate) fn new(
        joint: Entity,
        mesh: Handle<Mesh>,
        material: Handle<FieldModelMaterial>,
        source_colors: Vec<[u8; 4]>,
        source_positions: Vec<Vec3>,
        model_vertex_indices: Vec<usize>,
    ) -> Self {
        Self {
            joint,
            mesh,
            material,
            water_splash_colors: FieldModelWaterSplashColorState::new(&source_colors),
            source_colors,
            source_positions,
            model_vertex_indices,
            water_splash_was_active: false,
        }
    }

    /// Stores generated shallow-water colors in display-space RGBA byte units.
    pub(crate) fn set_water_splash_colors(
        &mut self,
        colors: Vec<[u8; 4]>,
        path: quirks::water_splash::FieldModelWaterSplashColorPath,
    ) {
        self.water_splash_colors.active = true;
        self.water_splash_colors.colors = colors;
        self.water_splash_colors.path = path;
    }

    /// Clears generated shallow-water colors to neutral source-color state.
    pub(crate) fn clear_water_splash_colors(&mut self) {
        if self.water_splash_colors.active {
            self.water_splash_colors
                .colors
                .clone_from(&self.source_colors);
        }
        self.water_splash_colors.active = false;
        self.water_splash_colors.path =
            quirks::water_splash::FieldModelWaterSplashColorPath::LitSource;
    }
}

/// Mesh-local shallow-water color state consumed by field-model lighting.
#[derive(Debug, Clone)]
pub(crate) struct FieldModelWaterSplashColorState {
    /// Whether [`FieldModelWaterSplashColorState::colors`] affects the next lighting upload, owned by [`FieldModelLightMesh`].
    pub(crate) active: bool,
    /// Generated display-space RGBA bytes in [`Mesh::ATTRIBUTE_COLOR`] order.
    pub(crate) colors: Vec<[u8; 4]>,
    /// Lighting path used for [`FieldModelWaterSplashColorState::colors`], owned by [`FieldModelLightMesh`].
    pub(crate) path: quirks::water_splash::FieldModelWaterSplashColorPath,
}

impl FieldModelWaterSplashColorState {
    /// Builds neutral shallow-water color state from source display colors.
    fn new(source_colors: &[[u8; 4]]) -> Self {
        Self {
            active: false,
            colors: source_colors.to_vec(),
            path: quirks::water_splash::FieldModelWaterSplashColorPath::LitSource,
        }
    }
}

/// Applies routed custom-lighting commands to field-model light state.
fn field_model_apply_custom_light_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<(&FieldEntity, &mut FieldModelLightState)>,
) {
    for (entity_index, command) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::ApplyEntityLightMatrix { entity, command } => Some((entity, command)),
                _ => None,
            })
    {
        let Some((_, mut light_state)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "Custom-lighting target entity {} is not assigned to a field model",
                entity_index
            );
            if !matches!(command, ScriptLightMatrixCommand::StepPersistent) {
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
            continue;
        };

        match command {
            ScriptLightMatrixCommand::ApplyOnce { matrix } => {
                light_state.apply_custom_light_once(matrix);
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
            ScriptLightMatrixCommand::SetupPersistent { matrix } => {
                light_state.setup_persistent_custom_light(matrix);
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
            ScriptLightMatrixCommand::StepPersistent => {
                if !light_state.step_persistent_custom_light() {
                    warn!(
                        "Custom-lighting step for entity {} has no stored matrix",
                        entity_index
                    );
                }
            }
        }
    }
}

/// Uploads field-model lighting uniforms after transforms propagate.
///
/// Runs during regular render frames and the data-loaded render-prep frame.
///
/// The data-loaded pass runs before [`FieldPhase::Ready`] so the first visible
/// frame has current lighting uniforms after [`TransformSystems::Propagate`]
/// updates model transforms. The system runs before [`AssetEventSystems`] so
/// shallow-water source color writes are marked for the same render extraction
/// cycle when the field-specific water path is active.
pub(super) fn field_model_update_lighting(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FieldModelMaterial>>,
    mut models: Query<(&mut FieldModelLightState, &FieldModelMeshEntities)>,
    mut light_meshes: Query<&mut FieldModelLightMesh>,
) {
    for (mut light_state, mesh_entities) in models.iter_mut() {
        let shine_material = light_state.shine.material_values();

        for mesh_entity in &mesh_entities.meshes {
            let Ok(mut light_mesh) = light_meshes.get_mut(*mesh_entity) else {
                warn!("Field model lighting skipped mesh entity without lighting data");
                continue;
            };
            let water_splash_active = light_mesh.water_splash_colors.active;
            let color_offset = if water_splash_active {
                Vec3::ZERO
            } else {
                light_state.color_offset
            };
            let lighting_mode = match &light_mesh.water_splash_colors.path {
                quirks::water_splash::FieldModelWaterSplashColorPath::FinalUnlit
                    if water_splash_active =>
                {
                    FieldModelLightingMode::Unlit
                }
                _ if light_state.unlit => FieldModelLightingMode::Unlit,
                _ if light_state.custom_active => FieldModelLightingMode::Custom,
                _ => FieldModelLightingMode::Standard,
            };

            if water_splash_active {
                let FieldModelLightMesh {
                    mesh,
                    water_splash_colors,
                    ..
                } = &mut *light_mesh;
                let mesh_handle = mesh.clone();
                write_display_vertex_colors(&mut meshes, &mesh_handle, &water_splash_colors.colors);
                light_mesh.water_splash_was_active = true;
            } else if light_mesh.water_splash_was_active {
                let mesh_handle = light_mesh.mesh.clone();
                write_display_vertex_colors(&mut meshes, &mesh_handle, &light_mesh.source_colors);
                light_mesh.water_splash_was_active = false;
            }

            let ambient = match lighting_mode {
                FieldModelLightingMode::Custom => light_state.custom_ambient,
                _ => light_state.ambient_floor,
            };
            if !update_model_uniform(&mut materials, &light_mesh.material, |uniform| {
                uniform.set_lighting_mode(lighting_mode);
                uniform.static_matrix = light_state.static_matrix;
                uniform.ambient_floor = ambient;
                uniform.view_lighting = 1.0;
                uniform.color_offset = color_offset;
                uniform.custom_direction = light_state.custom_direction;
                uniform.custom_color = light_state.custom_color;
                uniform.shine_point_radius = shine_material.point_radius;
                uniform.shine_params = shine_material.params;
            }) {
                warn!("Field model lighting skipped mesh with missing material asset");
            }
        }

        light_state.clear_transient_custom_light();
    }
}

/// Writes display-space RGBA byte colors to a mesh vertex color attribute.
fn write_display_vertex_colors(
    meshes: &mut Assets<Mesh>,
    mesh_handle: &Handle<Mesh>,
    display_colors: &[[u8; 4]],
) {
    let Some(mut mesh) = meshes.get_mut(mesh_handle) else {
        return;
    };

    let vertex_colors = display_colors
        .iter()
        .map(display_vertex_color)
        .collect::<Vec<[f32; 4]>>();

    mesh.insert_attribute(
        Mesh::ATTRIBUTE_COLOR,
        VertexAttributeValues::Float32x4(vertex_colors),
    );
}

/// Converts script light vectors into a matrix with one unit light vector per
/// row in Bevy mesh-local axes.
fn custom_light_direction_matrix(matrix: &ScriptLightMatrix) -> Mat3 {
    // Script vectors are already in lighting-vector space, without the
    // negation that file light vectors get. Lighting-vector space (x, y, z)
    // maps to the stored mesh-local axes as (x, -y, -z); Q4.12 / 4096 = 1.0.
    let [light_0, light_1, light_2] = matrix.direction.rows.map(|[x, y, z]| {
        Vec3::new(
            f32::from(x) / 4096.0,
            -f32::from(y) / 4096.0,
            -f32::from(z) / 4096.0,
        )
    });
    Mat3::from_cols(light_0, light_1, light_2).transpose()
}

/// Converts script light colors into channel-by-row, light-by-column
/// coefficients.
fn custom_light_color_matrix(matrix: &ScriptLightMatrix) -> Mat3 {
    // Each byte is shifted left by 4 into Q4.12, so byte / 256 = coefficient.
    let [red, green, blue] = matrix
        .color
        .rows
        .map(|row| Vec3::from_array(row.map(|value| f32::from(value) / 256.0)));
    Mat3::from_cols(red, green, blue).transpose()
}

/// Converts the script ambient color into RGB coefficients.
fn custom_light_ambient(matrix: &ScriptLightMatrix) -> Vec3 {
    Vec3::from_array(matrix.ambient.map(|value| f32::from(value) / 255.0))
}

/// Converts display-space RGBA bytes into normalized mesh vertex-color values.
fn display_vertex_color(color: &[u8; 4]) -> [f32; 4] {
    [
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
        color[3] as f32 / 255.0,
    ]
}

/// Registers runtime field-model lighting systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FieldApply,
        field_model_apply_custom_light_messages.in_set(FieldApplySystems::Apply),
    )
    .add_systems(
        FieldPostUpdate,
        field_model_update_lighting
            .after(FieldModelRenderSystems::Shine)
            .in_set(FieldModelRenderSystems::Lighting)
            .run_if(field_running.or_else(in_state(FieldPhase::Load))),
    );
}
