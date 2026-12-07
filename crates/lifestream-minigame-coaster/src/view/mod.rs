//! Presents the Speed Square ride with Bevy entities.
//!
//! The view spawns the scene camera, the world meshes and the HUD camera.
//! After each ride tick the present systems place the camera, rebuild the
//! world meshes, draw the HUD and send the sound requests.
//!
//! # Coordinate space
//!
//! Ride positions use PSX world units with Y pointing down; Bevy world axes
//! negate Y and Z. The ride camera axes (right, down, forward) map to the
//! Bevy camera axes (right, up, back) through the same conversion. The
//! projection has a 45 degree vertical field of view, near plane `10` and
//! far plane `14300`.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Scene | [`SceneLayer::Minigame`] | World, actors, popup model and rails |
//! | HUD | [`UiPlane::Minigame`] | Beams, sight, power bar, score, pause and fade |

pub(crate) mod audio;
mod hud;
mod world;

use crate::{
    assets::CoasterAssets,
    scene::{coaster_scene, CoasterRun},
};
use audio::AudioWriters;
use hud::{HudQuad, HudView};
use lifestream_render::layer::{display_compositing, SceneLayer, UiPlane};
use lifestream_ui::{
    camera::{frame_camera, GameArea, UiFrame},
    LifestreamUi,
};
use world::{to_bevy, WorldView};

use bevy::{camera::visibility::RenderLayers, core_pipeline::tonemapping::Tonemapping, prelude::*};
use lifestream_app::scene::{Scene, SceneCamera};
use std::mem;

/// Vertical field of view in degrees.
const FIELD_OF_VIEW: f32 = 45.0;
/// Near plane in world units.
const NEAR: f32 = 10.0;
/// Far plane in world units.
const FAR: f32 = 14300.0;

/// Marks the scene camera.
#[derive(Component)]
pub(crate) struct CoasterCamera;

/// Returns the components that end with the ride scene.
pub(crate) fn scene_entity() -> impl Bundle {
    DespawnOnExit(coaster_scene())
}

/// Returns the render layer of the world meshes.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Spawns the cameras and the world meshes.
pub(crate) fn spawn(
    commands: &mut Commands,
    scene: Scene,
    assets: &CoasterAssets,
    meshes: &mut Assets<Mesh>,
) {
    commands.spawn((
        CoasterCamera,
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
            fov: FIELD_OF_VIEW.to_radians(),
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
    commands.spawn((
        frame_camera(UiPlane::Minigame),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        scene_entity(),
    ));
    let world = world::spawn(commands, assets, meshes);
    commands.insert_resource(world);
    commands.insert_resource(HudView::default());
}

/// Places the scene camera at the ride camera.
pub(crate) fn present_camera(
    If(run): If<Res<CoasterRun>>,
    mut cameras: Query<&mut Transform, With<CoasterCamera>>,
) {
    let view = &run.sim.view;
    // The view rows are the right, down and forward axes in ride axes.
    let right = to_bevy(view.rotation.row(0));
    let up = -to_bevy(view.rotation.row(1));
    let back = -to_bevy(view.rotation.row(2));
    let transform = Transform {
        translation: to_bevy(view.position.as_vec3()),
        rotation: Quat::from_mat3(&Mat3::from_cols(right, up, back)),
        scale: Vec3::ONE,
    };
    for mut camera in &mut cameras {
        *camera = transform;
    }
}

/// Rebuilds the world, actor and rail meshes.
pub(crate) fn present_world(
    If(run): If<Res<CoasterRun>>,
    If(view): If<Res<WorldView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    world::sync(&view, &run.sim, &mut meshes);
}

/// Draws the HUD.
pub(crate) fn present_hud(
    mut commands: Commands,
    If(run): If<Res<CoasterRun>>,
    If(assets): If<Res<CoasterAssets>>,
    If(mut view): If<ResMut<HudView>>,
    mut ui: LifestreamUi,
    mut quads: Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    area: Res<GameArea>,
) {
    let margin = UiFrame::new(area.logical_size()).map_or(0.0, |frame| -frame.left());
    hud::sync(
        &mut commands,
        &mut view,
        &run.sim,
        &assets,
        &mut ui.meshes,
        &mut ui.materials,
        &mut quads,
        margin,
    );
}

/// Sends and drains the sound requests of the last tick.
pub(crate) fn present_audio(If(mut run): If<ResMut<CoasterRun>>, mut writers: AudioWriters) {
    audio::play(mem::take(&mut run.sim.sounds), &mut writers);
}

/// Drops the view resources when the scene ends.
pub(crate) fn release(mut commands: Commands) {
    commands.remove_resource::<WorldView>();
    commands.remove_resource::<HudView>();
}
