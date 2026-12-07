//! Depth and half-transparency runtime for field models.
//!
//! This module owns the depth-only material used while `KAWAI/01` is active.
//! The material prevents Bevy's transparent phase from letting
//! half-transparent model fragments accumulate through their own geometry.
//!
//! `KAWAI/01` uses half-transparent model rendering. Bevy's transparent mesh
//! phase blends each submesh independently, which exposes overlap between body
//! pieces. This module adds hidden depth-writing children under the transparent
//! meshes in the transparent phase so the field scene renders first, then the
//! model's front surface blocks later transparent fragments from the same model.

use crate::entity::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{FieldApply, FieldApplySystems};

use bevy::{
    asset::{embedded_asset, AssetPath},
    camera::visibility::NoFrustumCulling,
    ecs::message::MessageReader,
    mesh::{skinning::SkinnedMesh, MeshVertexBufferLayoutRef},
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use lifestream_vm_field::{EntityCompletionKind, EntityIndex, KawaiCommand};
use log::warn;
use std::fmt::Display;

use super::{material::FieldModelMaterial, FieldModelMeshEntities};

/// Normalized material alpha written when scripted model half-transparency is enabled.
///
/// The value is derived from raw color alpha `0xc0` divided by `0xff`.
const HALF_TRANSPARENCY_ALPHA: f32 = 192.0 / 255.0;

/// Transparent-phase sort offset for depth occluders in camera-distance units.
///
/// Bevy sorts transparent meshes back-to-front by ascending distance, where
/// larger values are closer to the camera. The negative bias draws the
/// occluder before the visible mesh at the same center point.
const DEPTH_OCCLUDER_SORT_BIAS: f32 = -0.001;

/// Material used by invisible child meshes that write model depth.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(super) struct FieldModelDepthOccluderMaterial {
    /// Source texture sampled for alpha coverage in normalized UV space.
    ///
    /// Textured field-model meshes use the same image as the visible
    /// [`FieldModelMaterial::base_color_texture`]. Untextured meshes leave
    /// this unset and write depth for every covered triangle fragment.
    #[texture(0)]
    #[sampler(1)]
    base_color_texture: Option<Handle<Image>>,
}

/// Marks an invisible child mesh that writes model depth.
///
/// [`FieldModelHalfTransparency`] owns the child while `KAWAI/01` is active.
/// Visibility changes on the parent mesh also affect this child through the Bevy hierarchy.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldModelDepthOccluder;

/// Spawns a depth-only child mesh for a visible field-model mesh.
///
/// The child uses the parent mesh's [`Mesh`] and [`SkinnedMesh`] and samples
/// the parent texture alpha when present. It writes depth before the
/// visible transparent material so overlapping fragments from the same model do
/// not accumulate through Bevy's no-depth-write transparent phase.
pub(super) fn spawn_field_model_depth_occluder(
    commands: &mut Commands,
    depth_occluder_materials: &mut Assets<FieldModelDepthOccluderMaterial>,
    parent: Entity,
    mesh: &Handle<Mesh>,
    base_color_texture: Option<Handle<Image>>,
    skinned_mesh: &SkinnedMesh,
) -> (Entity, Handle<FieldModelDepthOccluderMaterial>) {
    let occluder_material =
        depth_occluder_materials.add(FieldModelDepthOccluderMaterial { base_color_texture });
    let occluder = commands
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(occluder_material.clone()),
            skinned_mesh.clone(),
            FieldModelDepthOccluder,
            NoFrustumCulling,
            Visibility::Inherited,
        ))
        .id();
    commands.entity(parent).add_child(occluder);

    (occluder, occluder_material)
}

impl Material for FieldModelDepthOccluderMaterial {
    /// Returns the render phase used by depth occluders.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// Returns the transparent-phase sort offset in camera-distance units.
    fn depth_bias(&self) -> f32 {
        DEPTH_OCCLUDER_SORT_BIAS
    }

    /// Returns the fragment shader that discards transparent source texels.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!(
                "field_model_depth_occluder.wesl"
            ))
            .with_source("embedded"),
        )
    }

    /// Disables color writes while enabling transparent-phase depth writes.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = descriptor.fragment.as_mut() {
            for target in fragment.targets.iter_mut().flatten() {
                target.write_mask = ColorWrites::empty();
            }
        }
        if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
            depth_stencil.depth_write_enabled = Some(true);
        }
        Ok(())
    }

    /// Returns whether depth occluders participate in shadow-map rendering.
    fn enable_shadows() -> bool {
        false
    }
}

/// Active script-owned half-transparency state on a field-model root entity.
#[derive(Component, Debug, Clone)]
struct FieldModelHalfTransparency {
    /// Visible material alpha state captured when transparency starts.
    materials: Vec<FieldModelHalfTransparencyMaterial>,
    /// Depth-only child entities spawned under source mesh entities for the active effect.
    occluders: Vec<Entity>,
    /// Depth-only material handles owned by the active effect.
    occluder_materials: Vec<Handle<FieldModelDepthOccluderMaterial>>,
}

/// Material alpha-state snapshot for script-owned half-transparency.
#[derive(Debug, Clone)]
struct FieldModelHalfTransparencyMaterial {
    /// Material whose alpha state was captured.
    material: Handle<FieldModelMaterial>,
    /// Alpha mode from before script-owned half-transparency changed the material.
    alpha_mode: AlphaMode,
    /// Material alpha in normalized units from before script-owned half-transparency changed the material.
    material_alpha: f32,
}

/// Applies routed half-transparency commands to visible model materials.
///
/// Runs during [`FieldVmSystems::VmApply`] after the field script host writes
/// [`KawaiCommand::SetEntityHalfTransparency`]. The system mutates material alpha
/// state and writes VM completion so `KAWAIW` can resume.
fn field_model_apply_half_transparency_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_model_materials: ResMut<Assets<FieldModelMaterial>>,
    mut depth_occluder_materials: ResMut<Assets<FieldModelDepthOccluderMaterial>>,
    field_entities: Query<(
        Entity,
        &FieldEntity,
        &FieldModelMeshEntities,
        Option<&FieldModelHalfTransparency>,
    )>,
    mesh_materials: Query<(&Mesh3d, &MeshMaterial3d<FieldModelMaterial>, &SkinnedMesh)>,
) {
    for (entity_index, enabled) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::SetEntityHalfTransparency { entity, enabled } => {
                    Some((entity, *enabled))
                }
                _ => None,
            })
    {
        let Some((model_entity, _, mesh_entities, transparency)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get(entity).ok())
        else {
            warn!(
                "Half-transparency target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        if enabled {
            if transparency.is_none() {
                let transparency = enable_half_transparency(
                    &mut commands,
                    &mut field_model_materials,
                    &mut depth_occluder_materials,
                    &mesh_materials,
                    mesh_entities,
                    entity_index,
                );
                commands.entity(model_entity).insert(transparency);
            }
        } else if let Some(transparency) = transparency {
            restore_half_transparency(
                &mut commands,
                &mut field_model_materials,
                &mut depth_occluder_materials,
                transparency,
                entity_index,
            );
            commands
                .entity(model_entity)
                .remove::<FieldModelHalfTransparency>();
        }

        simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
    }
}

/// Enables half-transparency and records each material's previous alpha state.
///
/// The function spawns depth-only children under the visible mesh entities so
/// [`Visibility`] changes on source meshes also affect the occluders.
fn enable_half_transparency(
    commands: &mut Commands,
    field_model_materials: &mut Assets<FieldModelMaterial>,
    depth_occluder_materials: &mut Assets<FieldModelDepthOccluderMaterial>,
    mesh_materials: &Query<(&Mesh3d, &MeshMaterial3d<FieldModelMaterial>, &SkinnedMesh)>,
    mesh_entities: &FieldModelMeshEntities,
    entity_index: &dyn Display,
) -> FieldModelHalfTransparency {
    let mut captured = Vec::with_capacity(mesh_entities.meshes.len());
    let mut occluders = Vec::with_capacity(mesh_entities.meshes.len());
    let mut occluder_materials = Vec::with_capacity(mesh_entities.meshes.len());
    for mesh_entity in &mesh_entities.meshes {
        let Ok((mesh_handle, field_model_material, skinned_mesh)) =
            mesh_materials.get(*mesh_entity)
        else {
            warn!(
                "Half-transparency skipped mesh without a material on entity {}",
                entity_index
            );
            continue;
        };

        let Some(mut material) = field_model_materials.get_mut(&field_model_material.0) else {
            warn!(
                "Half-transparency skipped missing material asset on entity {}",
                entity_index
            );
            continue;
        };
        let base_color_texture = material.base_color_texture.clone();
        captured.push(FieldModelHalfTransparencyMaterial {
            material: field_model_material.0.clone(),
            alpha_mode: material.alpha_mode,
            material_alpha: material.alpha(),
        });
        material.set_alpha_mode(AlphaMode::Blend);
        material.set_alpha(HALF_TRANSPARENCY_ALPHA);

        let (occluder, occluder_material) = spawn_field_model_depth_occluder(
            commands,
            depth_occluder_materials,
            *mesh_entity,
            &mesh_handle.0,
            base_color_texture,
            skinned_mesh,
        );
        occluders.push(occluder);
        occluder_materials.push(occluder_material);
    }

    FieldModelHalfTransparency {
        materials: captured,
        occluders,
        occluder_materials,
    }
}

/// Restores the captured alpha state.
///
/// The function despawns depth-only child entities and removes the material
/// assets created for the active half-transparency effect.
fn restore_half_transparency(
    commands: &mut Commands,
    field_model_materials: &mut Assets<FieldModelMaterial>,
    depth_occluder_materials: &mut Assets<FieldModelDepthOccluderMaterial>,
    transparency: &FieldModelHalfTransparency,
    entity_index: &EntityIndex,
) {
    for occluder in &transparency.occluders {
        commands.entity(*occluder).despawn();
    }
    for occluder_material in &transparency.occluder_materials {
        depth_occluder_materials.remove(occluder_material.id());
    }

    for snapshot in &transparency.materials {
        let Some(mut material) = field_model_materials.get_mut(&snapshot.material) else {
            warn!(
                "Half-transparency skipped missing material asset on entity {}",
                entity_index
            );
            continue;
        };
        material.set_alpha_mode(snapshot.alpha_mode);
        material.set_alpha(snapshot.material_alpha);
    }
}

/// Makes every model of the world half transparent; the model inspector uses it in place of `KAWAI/01`.
#[cfg(feature = "dev-tools")]
pub(super) fn enable_all(
    mut commands: Commands,
    mut field_model_materials: ResMut<Assets<FieldModelMaterial>>,
    mut depth_occluder_materials: ResMut<Assets<FieldModelDepthOccluderMaterial>>,
    models: Query<(Entity, &FieldModelMeshEntities)>,
    mesh_materials: Query<(&Mesh3d, &MeshMaterial3d<FieldModelMaterial>, &SkinnedMesh)>,
) {
    for (model, meshes) in &models {
        let transparency = enable_half_transparency(
            &mut commands,
            &mut field_model_materials,
            &mut depth_occluder_materials,
            &mesh_materials,
            meshes,
            &"inspected model",
        );
        commands.entity(model).insert(transparency);
    }
}

/// Registers the depth occluder material and its shader.
pub(super) fn register_material(app: &mut App) {
    embedded_asset!(app, "field_model_depth_occluder.wesl");
    app.add_plugins(MaterialPlugin::<FieldModelDepthOccluderMaterial>::default());
}

/// Queues the meshes and occluders of half-transparent models again for sorting.
///
/// Runs in [`PostUpdate`] after transform propagation, while
/// [`FieldModelHalfTransparency`] is active. Bevy's transparent phase keeps the
/// world position that sorts a mesh from when the mesh was last queued, and
/// queues a mesh again only when its mesh or material changes. A moving model
/// would otherwise sort its occluders and visible meshes by positions from
/// different times. In field `zmind3`, Cloud's eye mesh is queued again at every
/// blink at his current position, while the occluder of his hair keeps the
/// position from when his transparency started; as he moves away, the eyes draw
/// before the occluder and show through his hair. Marking the meshes changed
/// queues them every frame at their current position.
///
/// This works around Bevy issue
/// <https://github.com/bevyengine/bevy/issues/26390> (proposed fixes: pull
/// requests 25708 and 26371). Remove the system once the Bevy version in use
/// sorts moved transparent meshes by their current position.
fn field_model_refresh_transparent_sorting(
    models: Query<(&FieldModelMeshEntities, &FieldModelHalfTransparency)>,
    mut meshes: Query<&mut Mesh3d>,
) {
    for (mesh_entities, transparency) in &models {
        for entity in mesh_entities.meshes.iter().chain(&transparency.occluders) {
            if let Ok(mut mesh) = meshes.get_mut(*entity) {
                mesh.set_changed();
            }
        }
    }
}

/// Registers half-transparency messages and runtime systems.
pub(super) fn plugin(app: &mut App) {
    register_material(app);
    app.add_systems(
        FieldApply,
        field_model_apply_half_transparency_messages.in_set(FieldApplySystems::Apply),
    )
    .add_systems(
        PostUpdate,
        field_model_refresh_transparent_sorting.after(TransformSystems::Propagate),
    );
}
