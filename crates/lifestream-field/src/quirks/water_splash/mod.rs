//! Shallow-water KAWAI runtime for field models.
//!
//! `KAWAI/08` and `KAWAI/09` display the `sibuki1..4` splash textures and
//! apply underwater vertex-color tints for fields that define shallow-water
//! modes. This module keeps the script lifecycle, texture sequence, field
//! gates, projected thresholds, and generated water color buffers.
//!
//! # Runtime Units
//!
//! Bevy sprite size is expressed in field world units. The size derives from
//! the logical screen-space splash radius used by each field mode. Tint tests
//! project Bevy world-space mesh vertices through the active field camera and
//! emit display-space RGBA byte colors for field-model lighting to consume or
//! upload.

mod assets;
mod state;

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::FieldPostUpdate;
use crate::{
    animation::FieldAnimationState,
    camera::{FieldCamera, FieldModelCamera},
    entity::FieldEntity,
    field_running,
    model::{FieldModel, FieldModelLightMesh, FieldModelMeshEntities, FieldModelRenderSystems},
    Field, FieldDataLoadedSystems, FieldPhase, FieldSceneEntity,
};
use crate::{FieldApply, FieldApplySystems};
use lifestream_render::model::UnlitMaterial;
pub(crate) use state::{FieldModelWaterSplashColorPath, FieldModelWaterSplashEmitter};

use bevy::{camera::visibility::NoFrustumCulling, ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{EntityCompletionKind, KawaiCommand, KawaiWaterSplashCommand};
use log::warn;

use self::{
    assets::FieldModelWaterSplashAssets,
    state::{
        water_splash_emitter_transform, FieldModelWaterSplash, FieldModelWaterSplashMode,
        FieldModelWaterSplashProjectionCache,
    },
};

/// Stores the shallow-water splash mode selected for the loaded field.
///
/// Initialized from the field name during [`FieldPhase::Load`]. A `None`
/// mode means the loaded field does not support shallow-water KAWAI effects.
#[derive(Resource, Debug, Clone)]
struct FieldModelWaterSplashFieldMode {
    /// Field-specific splash mode selected from the loaded field name.
    mode: Option<FieldModelWaterSplashMode>,
}

/// Initializes the shallow-water field mode for the field being loaded.
///
/// Runs during [`FieldDataLoadedSystems::ContentLoad`] so startup
/// [`KawaiCommand::ApplyEntityWaterSplash`] handling can read
/// [`FieldModelWaterSplashFieldMode`] during [`FieldDataLoadedSystems::VmApply`].
fn field_model_initialize_water_splash_mode(mut commands: Commands, field: Res<Field>) {
    commands.insert_resource(FieldModelWaterSplashFieldMode {
        mode: match field.fld.name.as_str() {
            "del3" => Some(FieldModelWaterSplashMode::Del3),
            "qa" | "q_1" => Some(FieldModelWaterSplashMode::Q),
            "ujunon2" => Some(FieldModelWaterSplashMode::Ujunon2),
            "ujunon3" => Some(FieldModelWaterSplashMode::Ujunon3),
            "ujunon5" => Some(FieldModelWaterSplashMode::Ujunon5),
            "blue_2" => Some(FieldModelWaterSplashMode::Blue2),
            _ => None,
        },
    });
}

/// Applies VM splash messages to target field-model roots.
fn field_model_apply_water_splash_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    field_mode: Res<FieldModelWaterSplashFieldMode>,
    mut field_entities: Query<(Entity, &FieldEntity, Option<&mut FieldModelWaterSplash>)>,
) {
    let Some(mode) = &field_mode.mode else {
        return;
    };
    for (entity_index, command) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::ApplyEntityWaterSplash { entity, command } => Some((entity, command)),
                _ => None,
            })
    {
        let Some((entity, _, splash)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "KAWAI water splash target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        match command {
            KawaiWaterSplashCommand::Setup {
                slot_index: _,
                threshold,
                tint,
                tint_by_height,
            } => {
                if let Some(mut splash) = splash {
                    despawn_water_splash_quads(&mut commands, &mut splash);
                }
                commands.entity(entity).insert(FieldModelWaterSplash::new(
                    *mode,
                    *threshold,
                    *tint,
                    *tint_by_height,
                ));
            }
            KawaiWaterSplashCommand::Step => {}
        }
    }
}

/// Removes splash quads after reset messages clear KAWAI-owned model effects.
fn field_model_reset_water_splash(
    mut commands: Commands,
    mut reset_messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<
        (
            Entity,
            &FieldEntity,
            Option<&mut FieldModelWaterSplash>,
            &FieldModelMeshEntities,
        ),
        With<FieldModel>,
    >,
    mut light_meshes: Query<&mut FieldModelLightMesh>,
) {
    for entity_index in reset_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            KawaiCommand::ResetEntityKawaiEffects { entity } => Some(entity),
            _ => None,
        })
    {
        for (entity, field_entity, splash, mesh_entities) in field_entities.iter_mut() {
            if field_entity.entity_index != *entity_index {
                continue;
            }
            if let Some(mut splash) = splash {
                despawn_water_splash_quads(&mut commands, &mut splash);
            }
            remove_water_splash_color_state(&mut light_meshes, &mesh_entities.meshes);
            commands.entity(entity).remove::<FieldModelWaterSplash>();
        }
    }
}

/// Despawns all runtime quads owned by one active splash component.
fn despawn_water_splash_quads(commands: &mut Commands, splash: &mut FieldModelWaterSplash) {
    for quad_entity in splash.quad_entities.iter() {
        commands.entity(*quad_entity).despawn();
    }
}

/// Updates active splash quad transforms and texture frames for rendering.
fn field_model_update_water_splashes(
    mut commands: Commands,
    assets: Res<FieldModelWaterSplashAssets>,
    field_camera: Res<FieldCamera>,
    mut splashes: Query<
        (
            Entity,
            &GlobalTransform,
            &FieldModelMeshEntities,
            &mut FieldModelWaterSplash,
            &FieldAnimationState,
        ),
        With<FieldModel>,
    >,
    children: Query<&Children>,
    emitters: Query<(&GlobalTransform, &FieldModelWaterSplashEmitter)>,
    mut light_meshes: Query<&mut FieldModelLightMesh>,
    mut quad_materials: Query<&mut MeshMaterial3d<UnlitMaterial>>,
    camera_query: Query<&GlobalTransform, With<FieldModelCamera>>,
    global_transforms: Query<&GlobalTransform>,
) {
    let Some(camera_transform) = camera_query.iter().next() else {
        return;
    };

    for (entity, model_transform, mesh_entities, mut splash, animation_state) in splashes.iter_mut()
    {
        update_water_splash_colors(
            &mut light_meshes,
            mesh_entities,
            model_transform,
            &field_camera,
            &splash,
            &global_transforms,
        );

        splash.advance_texture();
        let active_animation_id = animation_state.active_animation_id;
        let transforms = if matches!(active_animation_id, Some(id) if id != 0) {
            water_splash_transforms_for_model(
                entity,
                model_transform,
                camera_transform,
                &field_camera,
                &splash,
                &children,
                &emitters,
            )
        } else {
            Vec::new()
        };
        if transforms.is_empty() {
            despawn_water_splash_quads(&mut commands, &mut splash);
            splash.quad_entities.clear();
            continue;
        };
        let Some(material) = assets.materials.get(splash.texture_index).cloned() else {
            continue;
        };

        while splash.quad_entities.len() > transforms.len() {
            let Some(quad_entity) = splash.quad_entities.pop() else {
                break;
            };
            commands.entity(quad_entity).despawn();
        }

        for (quad_index, transform) in transforms.into_iter().enumerate() {
            let Some(quad_entity) = splash.quad_entities.get(quad_index).cloned() else {
                let quad_entity = commands
                    .spawn((
                        FieldSceneEntity::new(),
                        Mesh3d(assets.mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        NoFrustumCulling,
                        transform,
                    ))
                    .id();
                splash.quad_entities.push(quad_entity);
                continue;
            };
            commands.entity(quad_entity).insert(transform);
            if let Ok(mut quad_material) = quad_materials.get_mut(quad_entity) {
                quad_material.0 = material.clone();
            }
        }
    }
}

/// Updates generated water color buffers for all rendered meshes on a field model.
fn update_water_splash_colors(
    light_meshes: &mut Query<&mut FieldModelLightMesh>,
    mesh_entities: &FieldModelMeshEntities,
    model_transform: &GlobalTransform,
    field_camera: &FieldCamera,
    splash: &FieldModelWaterSplash,
    global_transforms: &Query<&GlobalTransform>,
) {
    let (_, _, model_translation) = model_transform.to_scale_rotation_translation();
    if !splash.contains_position(&model_translation) {
        remove_water_splash_color_state(light_meshes, &mesh_entities.meshes);
        return;
    }

    let mut projection_cache = FieldModelWaterSplashProjectionCache::default();
    for mesh_entity in mesh_entities.meshes.iter() {
        let Ok(mut light_mesh) = light_meshes.get_mut(*mesh_entity) else {
            continue;
        };
        let color_state = match global_transforms.get(light_mesh.joint) {
            Ok(joint_transform) => water_splash_colors_for_mesh(
                field_camera,
                splash,
                &light_mesh,
                joint_transform,
                &mut projection_cache,
            ),
            Err(_) => None,
        };

        if let Some((colors, color_path)) = color_state {
            light_mesh.set_water_splash_colors(colors, color_path);
        } else {
            light_mesh.clear_water_splash_colors();
        }
    }
}

/// Removes generated water color state from rendered mesh entities.
fn remove_water_splash_color_state(
    light_meshes: &mut Query<&mut FieldModelLightMesh>,
    mesh_entities: &[Entity],
) {
    for mesh_entity in mesh_entities.iter() {
        if let Ok(mut light_mesh) = light_meshes.get_mut(*mesh_entity) {
            light_mesh.clear_water_splash_colors();
        }
    }
}

/// Returns per-vertex colors and their lighting path after applying the water tint.
fn water_splash_colors_for_mesh(
    field_camera: &FieldCamera,
    splash: &FieldModelWaterSplash,
    light_mesh: &FieldModelLightMesh,
    joint_transform: &GlobalTransform,
    projection_cache: &mut FieldModelWaterSplashProjectionCache,
) -> Option<(Vec<[u8; 4]>, FieldModelWaterSplashColorPath)> {
    let mut has_tint = false;
    let colors = light_mesh
        .source_colors
        .iter()
        .zip(light_mesh.source_positions.iter())
        .zip(light_mesh.model_vertex_indices.iter())
        .map(|((source_color, source_position), model_vertex)| {
            let world_position = joint_transform.transform_point(*source_position);
            if !splash.tints_point(&world_position, field_camera, projection_cache) {
                return *source_color;
            }
            has_tint = true;
            splash.tinted_color(source_color, *model_vertex)
        })
        .collect::<Vec<[u8; 4]>>();

    splash
        .color_path(&light_mesh.source_colors, &colors, has_tint)
        .map(|color_path| (colors, color_path))
}

/// Returns all visible splash quad transforms for renderable joints under one field model.
fn water_splash_transforms_for_model(
    entity: Entity,
    model_transform: &GlobalTransform,
    camera_transform: &GlobalTransform,
    field_camera: &FieldCamera,
    splash: &FieldModelWaterSplash,
    children: &Query<&Children>,
    emitters: &Query<(&GlobalTransform, &FieldModelWaterSplashEmitter)>,
) -> Vec<Transform> {
    let mut projection_cache = FieldModelWaterSplashProjectionCache::default();
    children
        .iter_descendants(entity)
        .filter_map(|child| {
            let Ok((emitter_transform, emitter)) = emitters.get(child) else {
                return None;
            };
            water_splash_emitter_transform(
                model_transform,
                emitter_transform,
                emitter,
                camera_transform,
                field_camera,
                splash,
                &mut projection_cache,
            )
        })
        .collect()
}

/// Registers shallow-water splash messages, assets, and runtime systems.
pub(crate) fn plugin(app: &mut App) {
    assets::plugin(app);
    app.add_systems(
        OnEnter(FieldPhase::Load),
        field_model_initialize_water_splash_mode.in_set(FieldDataLoadedSystems::ContentLoad),
    )
    .add_systems(
        FieldApply,
        (
            field_model_apply_water_splash_messages,
            field_model_reset_water_splash,
        )
            .in_set(FieldApplySystems::Apply),
    )
    .add_systems(
        FieldPostUpdate,
        field_model_update_water_splashes
            .before(FieldModelRenderSystems::Lighting)
            .in_set(FieldModelRenderSystems::WaterSplash)
            .run_if(field_running),
    );
}
