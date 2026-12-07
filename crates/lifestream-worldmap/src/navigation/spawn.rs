//! Creates world navigation map and marker sprites at scene entry.
//!
//! Boot-owned images supply sprite handles. The scene owns the spawned entities
//! and removes them on world exit.

use super::{
    cone,
    marker::{BASE_FRAME, MARKERS},
    NavigationAssets, NavigationBinding, NavigationKind,
};
use crate::{vm::WorldRuntime, WorldMapKind, WorldSceneEntity};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::UI_HEIGHT;
use lifestream_ui::gradient::UiGradientMaterial;

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Creates navigation sprites when the selected family has map artwork.
/// Sprites render on the world UI camera below world fade and dialogs.
pub(super) fn spawn(
    mut commands: Commands,
    assets: Res<NavigationAssets>,
    runtime: Res<WorldRuntime>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<UiGradientMaterial>>,
) {
    let selection = &runtime.state.configuration.selection;
    let Some(artwork) = selection
        .map_artwork
        .as_ref()
        .filter(|_| !matches!(selection.family, WorldMapKind::Glacier))
    else {
        return;
    };
    commands.spawn((
        WorldSceneEntity::new(),
        NavigationBinding {
            kind: NavigationKind::Map(*artwork),
        },
        Sprite {
            image: assets.compact.clone(),
            rect: Some(Rect::new(1.0, 1.0, 71.0, 55.0)),
            custom_size: Some(Vec2::new(72.0, 56.0)),
            color: Color::srgba_u8(255, 255, 255, 0x80),
            ..default()
        },
        Transform::from_xyz(264.0, UI_HEIGHT - 184.0, UiPlane::HELPER_Z),
        Visibility::Hidden,
        RenderLayers::layer(UiPlane::World.id()),
    ));
    for marker in MARKERS {
        let color = marker.color;
        commands.spawn((
            WorldSceneEntity::new(),
            NavigationBinding {
                kind: NavigationKind::Marker(marker),
            },
            Sprite {
                image: assets.markers.clone(),
                rect: Some(BASE_FRAME),
                custom_size: Some(Vec2::splat(8.0)),
                color,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, UiPlane::HELPER_Z + 1.0),
            Visibility::Hidden,
            RenderLayers::layer(UiPlane::World.id()),
        ));
    }
    cone::spawn(&mut commands, &mut meshes, &mut materials);
}
