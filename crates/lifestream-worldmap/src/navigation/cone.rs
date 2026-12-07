//! Draws the controlled actor's yaw cone in rotating ground-camera mode.
//!
//! The cone is a scene-owned additive triangle, like the original's stream
//! (`0075a5d5`, blend mode 1: source alpha plus destination). Its apex is gray
//! `0x60` and its base corners are `(0x10, 0x10, 0x00)`, each at alpha `0x80`
//! (`world_draw_navigation_map`, `00767d68`). The base corners lie 4 pixels to
//! either side and 8 pixels above the apex on the compact map, twice that on
//! the expanded map. Its position follows the same canonical X/Z projection as
//! the map markers.

use super::NavigationLayout;
use crate::{
    camera::WorldCameraMode,
    frame::{self, WorldUiCamera},
    navigation::NavigationMode,
    session::WorldSimulation,
    WorldSceneEntity,
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::UI_HEIGHT;
use lifestream_ui::dialog::DialogHost;
use lifestream_ui::gradient::{UiGradientBlendMode, UiGradientMaterial};

use bevy::{
    asset::RenderAssetUsages, camera::visibility::RenderLayers, mesh::PrimitiveTopology, prelude::*,
};
use lifestream_types::WindowId;

/// Marks the direction cone for map presentation.
#[derive(Component)]
pub(crate) struct NavigationCone;

/// Registers a translucent cone over the scene's map overlay.
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiGradientMaterial>,
) {
    // Display-space color bytes normalize by 255; alpha 0x80 halves the added light.
    let apex = [
        0x60 as f32 / 255.0,
        0x60 as f32 / 255.0,
        0x60 as f32 / 255.0,
        0.5,
    ];
    let base = [0x10 as f32 / 255.0, 0x10 as f32 / 255.0, 0.0, 0.5];
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            // Camera yaw zero faces world -Z, which is upward in the UI map.
            vec![[0.0, 0.0, 0.0], [0.5, 1.0, 0.0], [-0.5, 1.0, 0.0]],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![apex, base, base]);
    let mesh = meshes.add(mesh);
    let material = materials.add(UiGradientMaterial::with_blend_mode(
        1.0,
        UiGradientBlendMode::Additive,
    ));
    commands.spawn((
        WorldSceneEntity::new(),
        NavigationCone,
        Mesh2d(mesh),
        MeshMaterial2d(material),
        Transform::from_xyz(0.0, 0.0, UiPlane::HELPER_Z + 0.5),
        Visibility::Hidden,
        RenderLayers::layer(UiPlane::World.id()),
    ));
}

/// Projects and rotates a cone only while the navigation map is displayed.
pub(crate) fn present(
    simulation: Res<WorldSimulation>,
    navigation: Res<NavigationMode>,
    dialogs: Res<DialogHost>,
    cameras: Query<&Camera, With<WorldUiCamera>>,
    mut cones: Query<(&NavigationCone, &mut Transform, &mut Visibility)>,
) {
    let layout = NavigationLayout::new(
        &navigation,
        &dialogs.slot(&WindowId::FIRST).phase(),
        &frame::current(&cameras),
    );
    for (_, mut transform, mut visibility) in &mut cones {
        let Some(actor) = simulation
            .controlled
            .as_ref()
            .and_then(|identity| simulation.actors.get(identity))
        else {
            *visibility = Visibility::Hidden;
            continue;
        };
        if !navigation.visible()
            || !matches!(
                simulation.camera.mode,
                WorldCameraMode::Rotating | WorldCameraMode::Flight
            )
        {
            *visibility = Visibility::Hidden;
            continue;
        }
        let point = layout.point(&actor.position);
        transform.translation = Vec3::new(point.x, UI_HEIGHT - point.y, UiPlane::HELPER_Z + 0.5);
        transform.rotation = Quat::from_rotation_z(-simulation.camera.current.yaw);
        transform.scale = Vec3::splat(if layout.expanded { 16.0 } else { 8.0 });
        *visibility = Visibility::Inherited;
    }
}
