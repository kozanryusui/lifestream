//! Main-screen camera setup.
//!
//! The main screen uses its own orthographic camera and render layer. It does
//! not reuse the dialog UI camera because the boot screen owns the whole frame
//! until the player chooses a game-start action.
//!
//! The camera carries [`FrameClip`], so the 320 by 240 view keeps uniform
//! logical pixels in any window: scale `min(width / 320, height / 240)`,
//! centered horizontally, top edge at the window top. The areas beside and
//! below the frame stay black.

use super::MainScreenEntity;
use lifestream_render::layer::{display_compositing, UiPlane};
use lifestream_ui::camera::FrameFit;

use bevy::camera::visibility::RenderLayers;
use bevy::camera::ScalingMode;
use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneCamera};

/// Main-screen viewport width in logical screen pixels.
pub(crate) const MAIN_SCREEN_WIDTH: f32 = 320.0;

/// Main-screen viewport height in logical screen pixels.
pub(crate) const MAIN_SCREEN_HEIGHT: f32 = 240.0;

/// Marker component for the orthographic main-screen camera.
///
/// Spawned by [`main_screen_spawn_camera`]. The camera stays authoritative for
/// main-screen entities until [`crate::title::TitlePhase::Exit`]
/// removes the boot screen.
#[derive(Component, Debug)]
pub(crate) struct MainScreenCamera;

/// Spawns the orthographic camera used by the main screen.
///
/// Runs during [`crate::title::TitlePhase::Load`]. The projection
/// covers the `320x240` logical viewport with `(0,0)` at the bottom-left
/// corner, and [`FrameClip`] limits the camera to the frame of the window.
pub(crate) fn main_screen_spawn_camera(mut commands: Commands) {
    commands.spawn((
        MainScreenEntity::new(),
        MainScreenCamera,
        SceneCamera {
            scene: Scene::Title,
            ready: true,
        },
        FrameFit::Clip,
        Camera2d,
        Camera {
            order: UiPlane::Title.order(),
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::from(OrthographicProjection {
            near: -1000.0,
            far: 1000.0,
            viewport_origin: Vec2::new(0.0, 0.0),
            scaling_mode: ScalingMode::Fixed {
                width: MAIN_SCREEN_WIDTH,
                height: MAIN_SCREEN_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, 999.0),
        RenderLayers::layer(UiPlane::Title.id()),
        display_compositing(),
    ));
}
