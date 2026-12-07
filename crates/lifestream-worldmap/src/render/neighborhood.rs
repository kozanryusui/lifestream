//! Maintains visible terrain placements and changed bridge geometry.
//!
//! A stage change rebuilds visible placements from the active terrain cells.
//! Neighborhood membership never controls geometry-query availability.

use super::{
    mesh::{self, DisplayBatch},
    refresh, TerrainPlacementRoot, TerrainScene, WorldTerrainMaterial,
};
use crate::{
    coordinates,
    environment::Environment,
    terrain::{TerrainStage, WorldTerrain},
    WorldMapKind, WorldSceneEntity,
};

use bevy::{
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::NoAutoAabb,
    },
    prelude::*,
};
use log::error;

/// Smallest supported terrain neighborhood radius in world units.
const MIN_NEIGHBORHOOD_RADIUS: f32 = coordinates::MESH_EXTENT as f32;
/// Largest supported terrain neighborhood radius in world units.
const MAX_NEIGHBORHOOD_RADIUS: f32 = 16.0 * coordinates::MESH_EXTENT as f32;
/// Extra mesh cells included beyond the radial viewport bound.
const NEIGHBORHOOD_PADDING: i32 = 2;
/// Number of canonical terrain mesh cells in the world grid.
const MESH_CELL_COUNT: usize = (coordinates::MESH_COLUMNS * coordinates::MESH_ROWS) as usize;

/// Maps a canonical terrain coordinate to its occupancy slot.
fn cell_index(coordinate: IVec2) -> usize {
    (coordinate.y * coordinates::MESH_COLUMNS + coordinate.x) as usize
}

/// Owns a displayed canonical mesh until it leaves the neighborhood or changes stage.
pub(super) struct Placement {
    /// Canonical X/Z mesh indices within the world grid.
    pub(super) coordinate: IVec2,
    /// Terrain stage selected when these display batches were built.
    pub(super) stage: TerrainStage,
    /// Parent of this placement's texture batches, removed on world exit.
    pub(super) root: Entity,
    /// Display mesh handles and source-vertex correspondence for this placement.
    pub(super) batches: Vec<DisplayBatch>,
}

/// Updates texture bindings, placement transforms, and changed bridge meshes before propagation.
pub(crate) fn present(
    mut commands: Commands,
    time: Res<Time<Real>>,
    terrain: Res<WorldTerrain>,
    mut scene: ResMut<TerrainScene>,
    environment: Res<Environment>,
    mut roots: Query<&mut Transform, With<TerrainPlacementRoot>>,
    mut bounds: Query<&mut Aabb>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WorldTerrainMaterial>>,
) {
    let scene = &mut *scene;
    let light = environment.light;
    scene.textures.clock.advance(time.delta());
    if let Err(error) = scene.textures.update(&mut materials) {
        error!("terrain texture playback failed: {error:#}");
        return;
    }
    let underwater = terrain.family == WorldMapKind::Underwater;
    let cutoff = scene.view.cutoff.unwrap_or(-1.0);
    let scale = scene.view.scale;
    let underwater = if underwater { 1.0 } else { 0.0 };
    let light = Vec4::new(
        f32::from(light[0]) / 255.0,
        f32::from(light[1]) / 255.0,
        f32::from(light[2]) / 255.0,
        0.0,
    );
    for handle in &scene.textures.materials {
        let Some(mut material) = materials.get_mut(handle) else {
            error!("terrain material is missing");
            return;
        };
        if material.uniform.curvature_cutoff != cutoff
            || material.uniform.curvature_scale != scale
            || material.uniform.underwater != underwater
            || material.uniform.light != light
        {
            material.uniform.curvature_cutoff = cutoff;
            material.uniform.curvature_scale = scale;
            material.uniform.underwater = underwater;
            material.uniform.light = light;
        }
    }
    let camera = scene.view.focus + scene.view.camera_origin;
    let center = coordinates::locate(&camera).mesh;
    let radius = scene
        .view_distance
        .clamp(MIN_NEIGHBORHOOD_RADIUS, MAX_NEIGHBORHOOD_RADIUS);
    let extent = coordinates::MESH_EXTENT as f32;
    let fraction = Vec2::new(camera.x.rem_euclid(extent), camera.z.rem_euclid(extent));
    let range = (radius / extent).ceil() as i32 + NEIGHBORHOOD_PADDING;
    let wanted: Vec<_> = (-range..=range)
        .flat_map(|z| {
            (-range..=range).filter_map(move |x| {
                let min = Vec2::new(x as f32, z as f32) * extent - fraction;
                // Cell bounds, rather than origins, cover diagonal viewport corners.
                let nearest = Vec2::ZERO.clamp(min, min + Vec2::splat(extent));
                if nearest.length_squared() > (radius + extent).powi(2) {
                    return None;
                }
                Some(IVec2::new(
                    (center.x + x).rem_euclid(coordinates::MESH_COLUMNS),
                    (center.y + z).rem_euclid(coordinates::MESH_ROWS),
                ))
            })
        })
        .collect();
    // Wanted coordinates are canonical after rem_euclid, as are retained placements.
    let mut wanted_cells = [false; MESH_CELL_COUNT];
    let mut placed_cells = [false; MESH_CELL_COUNT];
    for coordinate in &wanted {
        wanted_cells[cell_index(*coordinate)] = true;
    }
    let focus_changed = scene.previous_focus != Some(scene.view.focus);
    let curvature_changed = scene.previous_cutoff != scene.view.cutoff;
    let geometry_changed = scene.previous_revision != Some(terrain.revision);
    scene.placements.retain(|placement| {
        let keep =
            wanted_cells[cell_index(placement.coordinate)] && placement.stage == terrain.stage;
        if !keep {
            commands.entity(placement.root).despawn();
        } else {
            placed_cells[cell_index(placement.coordinate)] = true;
        }
        keep
    });
    for coordinate in wanted {
        let slot = cell_index(coordinate);
        if placed_cells[slot] {
            continue;
        }
        placed_cells[slot] = true;
        let (_, source) = terrain.mesh(coordinate);
        let batches = match mesh::batches(source, &scene.textures.slots, scene.inset) {
            Ok(batches) => batches,
            Err(error) => {
                error!("terrain mesh {coordinate}: {error:#}");
                return;
            }
        };
        let origin = scene.view.mesh_origin(coordinate);
        let root = commands
            .spawn((
                TerrainPlacementRoot,
                Transform::from_translation(origin),
                Visibility::default(),
                WorldSceneEntity::new(),
            ))
            .id();
        let mut display = Vec::with_capacity(batches.len());
        for (texture, mesh, vertices) in batches {
            let Some(material) = scene.textures.materials.get(texture) else {
                error!("terrain texture slot {texture} is missing");
                return;
            };
            let Some(mesh_bounds) = mesh.get_aabb() else {
                error!("terrain texture slot {texture} has no positions");
                return;
            };
            let handle = meshes.add(mesh);
            let entity = commands
                .spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(material.clone()),
                    ChildOf(root),
                    scene.view.terrain_bounds(&mesh_bounds, origin),
                    NoAutoAabb,
                ))
                .id();
            display.push(DisplayBatch {
                entity,
                mesh: handle,
                bounds: mesh_bounds,
                vertices,
            });
        }
        scene.placements.push(Placement {
            coordinate,
            stage: terrain.stage,
            root,
            batches: display,
        });
    }
    if geometry_changed {
        if let Err(error) = refresh::positions(scene, &terrain, &mut meshes) {
            error!("terrain display refresh failed: {error:#}");
            return;
        }
    }
    if focus_changed || curvature_changed || geometry_changed {
        for placement in &scene.placements {
            let origin = scene.view.mesh_origin(placement.coordinate);
            if focus_changed {
                if let Ok(mut transform) = roots.get_mut(placement.root) {
                    transform.translation = origin;
                }
            }
            for batch in &placement.batches {
                if let Ok(mut bound) = bounds.get_mut(batch.entity) {
                    *bound = scene.view.terrain_bounds(&batch.bounds, origin);
                }
            }
        }
    }
    scene.previous_focus = Some(scene.view.focus);
    scene.previous_cutoff = scene.view.cutoff;
    scene.previous_revision = Some(terrain.revision);
}
