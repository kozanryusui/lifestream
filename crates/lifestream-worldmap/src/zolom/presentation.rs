//! Draws twelve terrain-relative Zolom tiles from the `midg.tex` atlas.
//!
//! [`Zolom`] owns the trail and boot assets own the material. Scene entry
//! creates tile meshes; post-update places them from simulation samples.

use super::{Zolom, ZolomAssets, TRAIL_SAMPLES};
use crate::{
    coordinates::{self, NearbyImage},
    render::TerrainScene,
    terrain::{TerrainAccess, WorldTerrain},
    WorldSceneEntity,
};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};

/// Number of source tiles submitted from the 48-record trail.
const SEGMENT_COUNT: usize = 12;
/// Native half-size of each terrain-plane tile in world units.
const SEGMENT_HALF_SIZE: f32 = 300.0;
/// Atlas tile selected from tail through head by the native sprite initializer.
const SEGMENT_TILES: [u8; SEGMENT_COUNT] = [7, 6, 5, 4, 3, 3, 3, 3, 3, 2, 1, 0];

/// Associates a sprite with a four-sample interval in the Zolom trail ring.
#[derive(Component)]
pub(super) struct ZolomSegment {
    /// Zero-based index among the twelve drawn trail samples.
    index: usize,
}

/// Creates authored atlas quads when an accepted world scene starts.
pub(super) fn spawn(
    mut commands: Commands,
    assets: Res<ZolomAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let material = &assets.material;
    let size = assets.size;
    for (index, tile) in SEGMENT_TILES.iter().enumerate() {
        let left = f32::from(*tile) * 16.0;
        let [u0, v0, u1, v1] = [left / size.x, 0.0, (left + 15.0) / size.x, 15.0 / size.y];
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![
                    [-SEGMENT_HALF_SIZE, 0.0, -SEGMENT_HALF_SIZE],
                    [SEGMENT_HALF_SIZE, 0.0, -SEGMENT_HALF_SIZE],
                    [SEGMENT_HALF_SIZE, 0.0, SEGMENT_HALF_SIZE],
                    [-SEGMENT_HALF_SIZE, 0.0, -SEGMENT_HALF_SIZE],
                    [SEGMENT_HALF_SIZE, 0.0, SEGMENT_HALF_SIZE],
                    [-SEGMENT_HALF_SIZE, 0.0, SEGMENT_HALF_SIZE],
                ],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 6])
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_UV_0,
                // Atlas tiles face opposite the trail heading in local space.
                vec![[u1, v1], [u0, v1], [u0, v0], [u1, v1], [u0, v0], [u1, v0]],
            );
        let handle = meshes.add(mesh);
        commands.spawn((
            WorldSceneEntity::new(),
            ZolomSegment { index },
            Mesh3d(handle),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

/// Places visible trail samples in PostUpdate through the curved world view.
pub(super) fn present(
    zolom: Res<Zolom>,
    scene: Res<TerrainScene>,
    terrain: Res<WorldTerrain>,
    mut segments: Query<(&ZolomSegment, &mut Transform, &mut Visibility)>,
) {
    for (segment, mut transform, mut visibility) in &mut segments {
        if !zolom.enabled || zolom.trail.len() != TRAIL_SAMPLES || segment.index >= SEGMENT_COUNT {
            *visibility = Visibility::Hidden;
            continue;
        }
        // The first tile starts near the tail, and the last ends behind the head.
        let sample = (zolom.next + 2 + segment.index * 4) % TRAIL_SAMPLES;
        let Some(sample) = zolom.trail.get(sample) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let position = &sample.position;
        let delta = coordinates::displacement(&scene.view.focus, position, NearbyImage::Display);
        if delta.x.abs() > 30000.0 || delta.y.abs() > 30000.0 {
            *visibility = Visibility::Hidden;
            continue;
        }
        let floor = terrain.sample(position, position.y);
        let Some(floor) = floor.filter(|hit| TerrainAccess::Zolom.allows(&hit.attributes.terrain))
        else {
            *visibility = Visibility::Hidden;
            continue;
        };
        transform.translation = scene.view.vertex(Vec3::new(
            delta.x,
            floor.height - scene.view.focus.y + 2.0,
            delta.y,
        ));
        transform.rotation = Quat::from_rotation_y(sample.heading);
        *visibility = Visibility::Inherited;
    }
}
