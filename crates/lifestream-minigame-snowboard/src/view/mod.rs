//! Presents the snowboard run with Bevy entities.
//!
//! The view spawns the scene camera, the world meshes and two frame cameras.
//! After each run tick the present systems place the camera, rebuild the
//! world meshes, draw the sky and the HUD and send the sound requests.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Backdrop | [`SceneLayer::MinigameBackdrop`] | White clear, gradient bands and sky tiles |
//! | Scene | [`SceneLayer::Minigame`] | Ground, course objects, rider, ghost and shadow |
//! | Overlay | [`UiPlane::Minigame`] | Spray, HUD, menus and fades |
//!
//! # Coordinate space
//!
//! Run positions use world units relative to the course origin with Y
//! pointing down; Bevy world axes negate Y and Z. The camera maps a point to
//! view axes (right, down, forward) as `R * (point - target) + eye + (0,
//! lift, 0)`, so the camera sits at `target - R^T * (eye + (0, lift, 0))`.
//! The view axes map to the Bevy camera axes (right, up, back) through the
//! same conversion. The projection has a 56.15 degree vertical field of
//! view, near plane `64` and far plane `16384`.

pub(crate) mod audio;
mod hud;
mod world;

use crate::{
    assets::SnowboardAssets,
    scene::SnowboardRun,
    sim::camera::{FAR, FIELD_OF_VIEW, NEAR},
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

/// Marks the scene camera.
#[derive(Component)]
pub(crate) struct SnowboardCamera;

/// Marks an entity that [`release`] despawns when either snowboard scene
/// ends.
#[derive(Component)]
pub(crate) struct SnowboardEntity;

/// Returns the components that end the entity with the snowboard scene.
pub(crate) fn scene_entity() -> impl Bundle {
    SnowboardEntity
}

/// Returns the render layer of the world meshes.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Spawns the cameras and the world meshes.
pub(crate) fn spawn(
    commands: &mut Commands,
    scene: Scene,
    assets: &SnowboardAssets,
    meshes: &mut Assets<Mesh>,
) {
    // The backdrop camera clears to white: the run clears every frame to
    // white before it draws the sky.
    commands
        .spawn((
            frame_camera(UiPlane::Minigame),
            SceneCamera {
                scene: scene.clone(),
                ready: true,
            },
            scene_entity(),
        ))
        .insert((
            Camera {
                order: SceneLayer::MinigameBackdrop.order(),
                clear_color: ClearColorConfig::Custom(Color::WHITE),
                ..default()
            },
            RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        ));
    commands.spawn((
        SnowboardCamera,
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

/// Places the scene camera at the run camera.
pub(crate) fn present_camera(
    If(run): If<Res<SnowboardRun>>,
    mut cameras: Query<&mut Transform, With<SnowboardCamera>>,
) {
    let camera = &run.sim.camera;
    let rotation = camera.rotation();
    let eye = Vec3::from(camera.eye) + Vec3::new(0.0, camera.lift, 0.0);
    let position = Vec3::from(camera.target) - rotation.transpose() * eye;
    // The rotation rows are the right, down and forward axes in run axes.
    let right = to_bevy(rotation.row(0));
    let up = -to_bevy(rotation.row(1));
    let back = -to_bevy(rotation.row(2));
    let transform = Transform {
        translation: to_bevy(position),
        rotation: Quat::from_mat3(&Mat3::from_cols(right, up, back)),
        scale: Vec3::ONE,
    };
    for mut camera in &mut cameras {
        *camera = transform;
    }
}

/// Rebuilds the world meshes.
pub(crate) fn present_world(
    If(run): If<Res<SnowboardRun>>,
    If(assets): If<Res<SnowboardAssets>>,
    If(view): If<Res<WorldView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    world::sync(&view, &run.sim, &assets, &mut meshes);
}

/// Draws the sky, the spray and the HUD.
pub(crate) fn present_hud(
    mut commands: Commands,
    If(run): If<Res<SnowboardRun>>,
    If(assets): If<Res<SnowboardAssets>>,
    If(mut view): If<ResMut<HudView>>,
    mut ui: LifestreamUi,
    mut quads: Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    area: Res<GameArea>,
) {
    // The margin converts from frame pixels to run pixels: `* 2`.
    let margin = UiFrame::new(area.logical_size()).map_or(0.0, |frame| -frame.left() * 2.0);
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
pub(crate) fn present_audio(If(mut run): If<ResMut<SnowboardRun>>, mut writers: AudioWriters) {
    audio::play(mem::take(&mut run.sim.sounds), &mut writers);
}

/// Despawns the scene entities and drops the view resources when the scene
/// ends.
pub(crate) fn release(mut commands: Commands, entities: Query<Entity, With<SnowboardEntity>>) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<WorldView>();
    commands.remove_resource::<HudView>();
}
