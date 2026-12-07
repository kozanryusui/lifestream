//! Creates sky quads and the scene sky camera.
//!
//! The gradient mesh changes color per scene. Cloud and Meteor meshes retain
//! their source rectangles across entries; presentation moves their quads.

use super::{
    material::{SkyMaterial, SkyMaterialMode},
    SkyArtwork, SkyCameraBinding, SkyCloudTile, SkyGradient, SkyMeteor,
};
use crate::{WorldMapKind, WorldSceneEntity};
use bevy::{
    asset::RenderAssetUsages,
    camera::{visibility::RenderLayers, ClearColorConfig, ScalingMode},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_render::layer::{display_compositing, SceneLayer};

/// Creates a centered quad with source UVs bounded by its authored image size.
pub(crate) fn quad(width: f32, height: f32, u: f32, v: f32) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-width / 2.0, -height / 2.0, 0.0],
                [width / 2.0, -height / 2.0, 0.0],
                [width / 2.0, height / 2.0, 0.0],
                [-width / 2.0, height / 2.0, 0.0],
            ],
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, v], [u, v], [u, 0.0], [0.0, 0.0]],
        )
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// Queues a background camera and surface geometry for a world scene.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SkyMaterial>,
    family: &WorldMapKind,
    artwork: &SkyArtwork,
) {
    commands.spawn((
        WorldSceneEntity::new(),
        SkyCameraBinding,
        SceneCamera {
            scene: Scene::World,
            ready: false,
        },
        Camera2d,
        Camera {
            order: SceneLayer::WorldSky.order(),
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        display_compositing(),
        Projection::from(OrthographicProjection {
            near: -1000.0,
            far: 1200.0,
            viewport_origin: Vec2::ZERO,
            scaling_mode: ScalingMode::Fixed {
                width: 320.0,
                height: 240.0,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, 999.0),
        RenderLayers::layer(SceneLayer::WorldSky.id()),
    ));
    if !matches!(family, WorldMapKind::Surface) {
        return;
    }
    let mut gradient = quad(360.0, 1.0, 1.0, 1.0);
    gradient.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0; 4]; 4]);
    let gradient = meshes.add(gradient);
    let gradient_material = materials.add(SkyMaterial {
        tint: Vec4::ONE,
        uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
        image: artwork.white.clone(),
        mode: SkyMaterialMode::Gradient,
    });
    commands.spawn((
        WorldSceneEntity::new(),
        SkyGradient,
        Mesh2d(gradient),
        MeshMaterial2d(gradient_material),
        Transform::from_xyz(160.0, 120.0, -10.0),
        RenderLayers::layer(SceneLayer::WorldSky.id()),
    ));
    for tile in 0..3 {
        commands.spawn((
            WorldSceneEntity::new(),
            SkyCloudTile { tile },
            Mesh2d(artwork.cloud_mesh.clone()),
            MeshMaterial2d(artwork.cloud_material.clone()),
            Transform::from_xyz(0.0, 0.0, -8.0),
            RenderLayers::layer(SceneLayer::WorldSky.id()),
            Visibility::Hidden,
        ));
    }
    commands.spawn((
        WorldSceneEntity::new(),
        SkyMeteor,
        Mesh2d(artwork.meteor_mesh.clone()),
        MeshMaterial2d(artwork.meteor_material.clone()),
        Transform::from_xyz(160.0, 0.0, -7.0),
        RenderLayers::layer(SceneLayer::WorldSky.id()),
        Visibility::Hidden,
    ));
}
