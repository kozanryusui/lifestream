//! Presents the Fort Condor battle with Bevy entities.
//!
//! The view spawns three cameras. After each battle tick the present
//! systems rebuild the map backdrop, the unit models and the HUD overlay
//! and send the sound requests.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Backdrop | [`SceneLayer::MinigameBackdrop`] | Black clear, map tiles or the help image |
//! | Scene | [`SceneLayer::Minigame`] | Unit, projectile, marker and shop models |
//! | Overlay | [`UiPlane::Minigame`] | HUD sprites, explosions, rectangles |
//!
//! # View frame
//!
//! The module shows 320 by 220 pixels of the map between 10 row borders.
//! The view fills the window instead: its 220 rows span the window height
//! and its width follows the window aspect. The extra width shows more of
//! the 512 pixel wide map around the 320 pixel game view; [`ViewFrame`]
//! keeps the view inside the map and the game view inside the view.
//!
//! # Projection
//!
//! The module projects camera-space points as `(160, 120) + focal * (x, y)
//! / z` on its 320 by 240 frame. Row 120 is the center of the 220 row view,
//! so the scene camera uses a vertical field of view of `2 * atan(110 /
//! focal)` with the focal length `1979` of `camera.bin`. Camera-space X
//! shifts by the distance between the game view center and the view center.

pub(crate) mod audio;
mod hud;
mod models;
mod screen;

use crate::{assets::CondorAssets, scene::CondorRun};
use audio::AudioWriters;
use lifestream_render::{
    layer::{display_compositing, SceneLayer, UiPlane},
    model::ModelMaterial,
};
use lifestream_ui::{camera::GameArea, LifestreamUi};
use models::{ModelEntity, ModelView};
use screen::{QuadPool, ScreenQuad};

use bevy::{
    camera::{visibility::RenderLayers, ScalingMode},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
};
use lifestream_app::scene::{Minigame, Scene, SceneCamera};
use std::mem;

/// Near plane in camera-space units.
const NEAR: f32 = 16.0;
/// Far plane in camera-space units.
const FAR: f32 = 0x8000 as f32;
/// Map width in pixels.
const MAP_WIDTH: f32 = 512.0;
/// Width of the game view in pixels.
const GAME_WIDTH: f32 = 320.0;
/// Z of the view cameras above the quads.
const VIEW_CAMERA_Z: f32 = 100.0;

/// Holds the view rectangle on the map.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewFrame {
    /// Width in view pixels: 220 rows times the window aspect.
    pub width: f32,
    /// Map X of the left edge.
    pub left: f32,
}

impl ViewFrame {
    /// Height of the view in pixels.
    pub(crate) const HEIGHT: f32 = 220.0;

    /// Returns the view of a window aspect at a scroll X: centered on the
    /// game view, moved inside the map; a view wider than the map centers on
    /// it.
    fn new(aspect: f32, scroll_x: i16) -> Self {
        let width = Self::HEIGHT * aspect;
        let centered = f32::from(scroll_x) + GAME_WIDTH / 2.0 - width / 2.0;
        let left = if width >= MAP_WIDTH {
            (MAP_WIDTH - width) / 2.0
        } else {
            centered.clamp(0.0, MAP_WIDTH - width)
        };
        Self { width, left }
    }

    /// Returns the X of the game view's left edge in view pixels.
    pub(crate) fn game_offset(&self, scroll_x: i16) -> f32 {
        f32::from(scroll_x) - self.left
    }
}

/// Returns the view frame of the game area at a scroll X.
fn view_frame(area: &GameArea, scroll_x: i16) -> ViewFrame {
    let aspect = if area.size.y > 0 {
        area.size.x as f32 / area.size.y as f32
    } else {
        GAME_WIDTH / ViewFrame::HEIGHT
    };
    ViewFrame::new(aspect, scroll_x)
}

/// Returns a view camera bundle: an orthographic camera with the origin at
/// the window's top-left corner and 220 view pixels across the window
/// height.
fn view_camera(order: isize, layer: usize, clear: ClearColorConfig) -> impl Bundle {
    (
        Camera2d,
        SceneCamera {
            scene: Scene::Minigame(Minigame::FortCondor),
            ready: true,
        },
        Camera {
            order,
            clear_color: clear,
            ..default()
        },
        Projection::from(OrthographicProjection {
            viewport_origin: Vec2::new(0.0, 1.0),
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: ViewFrame::HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, VIEW_CAMERA_Z),
        RenderLayers::layer(layer),
        display_compositing(),
        scene_entity(),
    )
}

/// Marks the scene camera.
#[derive(Component)]
pub(crate) struct CondorCamera;

/// Marks an entity that [`release`] despawns when the scene ends.
#[derive(Component)]
pub(crate) struct CondorEntity;

/// Returns the components that end the entity with the Fort Condor scene.
pub(crate) fn scene_entity() -> impl Bundle {
    CondorEntity
}

/// Returns the render layer of the models.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Holds the quad pools of the backdrop and the overlay.
#[derive(Resource, Default)]
pub(crate) struct ScreenView {
    /// Backdrop quads.
    backdrop: QuadPool,
    /// Overlay quads.
    overlay: QuadPool,
}

/// Spawns the cameras and the view resources.
pub(crate) fn spawn(commands: &mut Commands, scene: Scene, focal_length: i16) {
    commands.spawn(view_camera(
        SceneLayer::MinigameBackdrop.order(),
        SceneLayer::MinigameBackdrop.id(),
        ClearColorConfig::Custom(Color::BLACK),
    ));
    commands.spawn((
        CondorCamera,
        Camera3d::default(),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        Camera {
            order: SceneLayer::Minigame.order(),
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 2.0 * (ViewFrame::HEIGHT / 2.0 / f32::from(focal_length.max(1))).atan(),
            near: NEAR,
            far: FAR,
            ..default()
        }),
        Tonemapping::Linear,
        display_compositing(),
        scene_layer(),
        Transform::default(),
        scene_entity(),
    ));
    commands.spawn(view_camera(
        UiPlane::Minigame.order(),
        UiPlane::Minigame.id(),
        ClearColorConfig::None,
    ));
    commands.insert_resource(ScreenView::default());
    commands.insert_resource(ModelView::default());
}

/// Rebuilds the backdrop and overlay quads.
pub(crate) fn present_screen(
    mut commands: Commands,
    If(run): If<Res<CondorRun>>,
    If(assets): If<Res<CondorAssets>>,
    If(mut view): If<ResMut<ScreenView>>,
    mut ui: LifestreamUi,
    mut quads: Query<(&mut Visibility, &mut Transform), With<ScreenQuad>>,
    area: Res<GameArea>,
) {
    let view = &mut *view;
    let frame = view_frame(&area, run.sim.scroll[0]);
    let backdrop = hud::backdrop(&run.sim, &assets, &frame);
    view.backdrop.sync(
        &backdrop,
        &RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        &mut commands,
        &mut ui.meshes,
        &mut ui.materials,
        &mut quads,
    );
    let overlay = hud::overlay(&run.sim, &assets, &frame);
    view.overlay.sync(
        &overlay,
        &RenderLayers::layer(UiPlane::Minigame.id()),
        &mut commands,
        &mut ui.meshes,
        &mut ui.materials,
        &mut quads,
    );
}

/// Places the unit models.
#[allow(clippy::type_complexity)]
pub(crate) fn present_models(
    mut commands: Commands,
    If(run): If<Res<CondorRun>>,
    If(assets): If<Res<CondorAssets>>,
    If(mut view): If<ResMut<ModelView>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut entities: Query<
        (
            &mut Visibility,
            &mut Transform,
            &mut Mesh3d,
            &mut MeshMaterial3d<ModelMaterial>,
        ),
        With<ModelEntity>,
    >,
    area: Res<GameArea>,
) {
    let frame = view_frame(&area, run.sim.scroll[0]);
    models::sync(
        &mut commands,
        &mut view,
        &run.sim,
        &frame,
        &assets,
        &mut materials,
        &mut entities,
    );
}

/// Sends and drains the sound requests of the last tick.
pub(crate) fn present_audio(If(mut run): If<ResMut<CondorRun>>, mut writers: AudioWriters) {
    audio::play(mem::take(&mut run.sim.sounds), &mut writers);
}

/// Despawns the scene entities and drops the view resources when the scene
/// ends.
pub(crate) fn release(mut commands: Commands, entities: Query<Entity, With<CondorEntity>>) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<ScreenView>();
    commands.remove_resource::<ModelView>();
}
