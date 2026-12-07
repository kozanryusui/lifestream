//! Reconciles logical world actors with hierarchies and isolated material state.
//!
//! Physical and script state remain authoritative. Render replacement happens
//! before pose sampling, while recoloring changes only actor-owned materials.

use super::{
    presentation::{ActorBinding, ActorSource},
    ActorMaterials, HighwindAppearance, ModelCatalog, WorldModel,
};
use crate::{
    render::TerrainScene, session::WorldSimulation, terrain::WorldTerrain, vm::WorldRuntime,
};
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_render::model::{update_model_uniform, ModelLightingMode, ModelMaterial};

use bevy::prelude::*;
use lifestream_state::WorldMapKind;
use lifestream_vm_world::host::presentation::environment::{ChocoboColor, SubmarineColor};
use log::error;

/// Yellow chocobo signed display-byte RGB offset.
const YELLOW_OFFSET: Vec3 = Vec3::new(50.0, 50.0, -30.0);
/// Green chocobo signed display-byte RGB offset.
const GREEN_OFFSET: Vec3 = Vec3::new(-30.0, 50.0, -30.0);
/// Blue chocobo signed display-byte RGB offset.
const BLUE_OFFSET: Vec3 = Vec3::new(-30.0, 50.0, 50.0);
/// Black chocobo signed display-byte RGB offset.
const BLACK_OFFSET: Vec3 = Vec3::new(-80.0, -80.0, -80.0);
/// Gold chocobo signed display-byte RGB offset.
const GOLD_OFFSET: Vec3 = Vec3::new(69.0, 17.0, -147.0);
/// Red submarine signed display-byte RGB offset.
const RED_SUBMARINE_OFFSET: Vec3 = Vec3::new(0.0, -255.0, -255.0);
/// Gray submarine signed display-byte RGB offset.
const GRAY_SUBMARINE_OFFSET: Vec3 = Vec3::new(-17.0, -15.0, 10.0);

/// Creates and removes model hierarchies after script population changes and before pose sampling.
pub(crate) fn reconcile(
    models: Res<ModelCatalog>,
    mut commands: Commands,
    bindings_query: Query<(Entity, &ActorBinding)>,
    simulation: Res<WorldSimulation>,
    choice: Res<HighwindAppearance>,
    stack: Res<State<SceneStack>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let bindings: Vec<_> = bindings_query
        .iter()
        .map(|(entity, binding)| (entity, binding.source.clone(), binding.model))
        .collect();
    let mut spawn = Vec::new();
    let mut remove = Vec::new();
    if stack.active != Scene::World {
        return;
    }
    for (entity, id, model) in &bindings {
        if id.model(&simulation, &choice.highwind) != Some(*model) {
            remove.push(*entity);
        }
    }
    let sources = simulation
        .actors
        .keys()
        .flat_map(|id| [ActorSource::Script(*id), ActorSource::HighwindTail(*id)])
        .chain((0..simulation.glacier_markers.len()).map(ActorSource::GlacierPole));
    for id in sources {
        let Some(model) = id.model(&simulation, &choice.highwind) else {
            continue;
        };
        if bindings
            .iter()
            .any(|(_, identity, resource)| identity == &id && resource == &model)
        {
            continue;
        }
        // Unresolved logical model IDs retain script state without render resources.
        if let Some(assets) = models.select(&model, &choice.highwind) {
            spawn.push((id, model, assets.clone()));
        }
    }
    for entity in remove {
        commands.entity(entity).despawn();
    }
    for (identity, model, assets) in spawn {
        match assets.spawn(&mut commands, &mut materials) {
            Ok(entity) => {
                commands.entity(entity).insert(ActorBinding {
                    source: identity,
                    model,
                });
            }
            Err(error) => {
                error!("world model {model:?}: {error:#}");
            }
        }
    }
}

/// Applies script color offsets to each instance before render extraction.
pub(crate) fn recolor(
    actors: Query<(&ActorBinding, &ActorMaterials)>,
    session: Res<WorldRuntime>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (binding, handles) in &actors {
        let offset = match binding.model {
            WorldModel::Chocobo => YELLOW_OFFSET,
            WorldModel::RiddenChocobo => match session.state.chocobo_color.as_ref() {
                Some(ChocoboColor::Yellow) => YELLOW_OFFSET,
                Some(ChocoboColor::Green) => GREEN_OFFSET,
                Some(ChocoboColor::Blue) => BLUE_OFFSET,
                Some(ChocoboColor::Black) => BLACK_OFFSET,
                Some(ChocoboColor::Gold) => GOLD_OFFSET,
                None => Vec3::ZERO,
            },
            WorldModel::Submarine => match session.state.submarine_color.as_ref() {
                Some(SubmarineColor::Red) => RED_SUBMARINE_OFFSET,
                Some(SubmarineColor::Gray) => GRAY_SUBMARINE_OFFSET,
                None => Vec3::ZERO,
            },
            _ => Vec3::ZERO,
        };
        for handle in &handles.handles {
            if let Some(mut material) = materials.get_mut(handle) {
                if material.uniform.color_offset != offset {
                    material.uniform.color_offset = offset;
                }
            }
        }
    }
}

/// Uploads world model lights, curvature and depth darkening after transforms propagate.
///
/// The shader derives the joint and camera rotations from the mesh and view
/// transforms, so materials change only when the light or curvature changes.
pub(crate) fn light(
    actors: Query<(&ActorBinding, &ActorMaterials, &Transform)>,
    terrain: Res<WorldTerrain>,
    scene: Res<TerrainScene>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let curvature_cutoff = scene.view.cutoff.unwrap_or(-1.0);
    let curvature_scale = scene.view.scale;
    // Every world actor uses the same scene light and view for this render pass.
    // World model lights have their own directions and colors. The fixed
    // source axis basis (x, z, -y) becomes (x, -z, y) in Bevy model axes.
    let (direction, ambient) = if terrain.family == WorldMapKind::Underwater {
        (Vec3::Z, Vec3::new(32.0, 32.0, 48.0) / 255.0)
    } else {
        (
            (Vec3::new(0.160_889, 0.984_863, -0.100_342) * 110.0
                + Vec3::new(-0.375, -0.448_975, 0.817_627) * 170.0
                + Vec3::new(0.712_891, -0.606_445, 0.359_863) * 60.0)
                / 255.0,
            Vec3::splat(64.0 / 255.0),
        )
    };
    let matrix = Mat3::from_cols(
        Vec3::splat(direction.x),
        Vec3::splat(direction.y),
        Vec3::splat(direction.z),
    );
    for (binding, handles, transform) in &actors {
        // The original applies the depth color request only to logical models
        // 0x11 Gelnika, 0x12 underwater reactor, 0x1a coral key, 0x1b
        // underwater object, 0x1c second submarine and 0x1e Emerald Weapon. It
        // never culls them by distance.
        let darkens = matches!(
            binding.model,
            WorldModel::Gelnika
                | WorldModel::UnderwaterReactor
                | WorldModel::CoralKey
                | WorldModel::UnderwaterObject
                | WorldModel::SubmarineVariant
                | WorldModel::EmeraldWeapon
        );
        let darkening = darkens.then(|| {
            // Native: a = clamp(255 - ((trunc(z / 4) - 4000) >> 3), 0, 255) for the
            // camera depth z of the model origin. The color moves toward the
            // black world tint by 1 - a / 255: full color up to about depth
            // 16031, black from depth (4000 + 255 * 8) * 4 = 24160.
            let depth = scene.view.depth(transform.translation);
            let steps = ((depth / 4.0).trunc() as i32 - 4000) >> 3;
            1.0 - (255 - steps).clamp(0, 255) as f32 / 255.0
        });
        for (_, handle) in &handles.joints {
            update_model_uniform(&mut materials, handle, |uniform| {
                uniform.set_lighting_mode(ModelLightingMode::Standard);
                uniform.static_matrix = matrix;
                uniform.ambient_floor = ambient;
                uniform.view_lighting = 1.0;
                uniform.world_curvature_cutoff = curvature_cutoff;
                uniform.world_curvature_scale = curvature_scale;
                if let Some(darkening) = darkening {
                    uniform.display_mix = Vec4::new(0.0, 0.0, 0.0, darkening);
                }
            });
        }
    }
}
