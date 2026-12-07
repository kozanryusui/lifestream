//! Owns the world UI camera that keeps world overlays at a uniform logical pixel scale.
//!
//! The camera draws [`UiPlane::World`] with the frame rules of
//! [`UiFrame`]: the 320 by 240 frame keeps its aspect ratio, sits centered
//! horizontally with its top edge at the window top, and wider or taller
//! windows add visible columns or rows. World overlays place themselves by
//! these rules:
//!
//! | Overlay | Placement |
//! | --- | --- |
//! | Dialog windows, expanded navigation map | Frame coordinates: the distance to the window top equals the original distance to row 0 |
//! | Compact navigation map, markers, cone | Keep the original distance to the window's right and bottom edges |
//! | Fade, flash, Glacier snow | Fill the visible area |
//!
//! The scene owns the camera. [`fit`] applies the frame each rendered frame;
//! presentation systems read the frame through [`current`].

use crate::{lifecycle::WorldEnterSystems, WorldPhase, WorldSceneEntity};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::{frame_camera, UiFrame, UI_HEIGHT, UI_WIDTH};

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneCamera};

/// Registers the world UI camera at scene entry and its per-frame fitting.
///
/// Scene entry spawns the camera in [`WorldEnterSystems::Display`]. [`fit`]
/// runs in [`PostUpdate`] before camera and transform updates while the world
/// owns presentation.
pub(super) struct WorldFramePlugin;

impl Plugin for WorldFramePlugin {
    /// Registers camera creation.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Ready),
            spawn.in_set(WorldEnterSystems::Display),
        );
    }
}

/// Marks the scene-owned orthographic camera that draws [`UiPlane::World`].
#[derive(Component)]
pub(crate) struct WorldUiCamera;

/// Creates the world UI camera for the entered scene.
fn spawn(mut commands: Commands) {
    commands.spawn((
        WorldSceneEntity::new(),
        WorldUiCamera,
        SceneCamera {
            scene: Scene::World,
            ready: true,
        },
        frame_camera(UiPlane::World),
    ));
}

/// Returns the frame of the world UI camera's window.
///
/// Returns the 320 by 240 frame at scale 1 while the camera or its target size is missing.
pub(crate) fn current(cameras: &Query<&Camera, With<WorldUiCamera>>) -> UiFrame {
    cameras
        .iter()
        .find_map(|camera| camera.logical_viewport_size().and_then(UiFrame::new))
        .unwrap_or(UiFrame {
            scale: 1.0,
            size: Vec2::new(UI_WIDTH, UI_HEIGHT),
            top: 0.0,
        })
}
