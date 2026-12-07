//! Presents the submarine run with Bevy entities.
//!
//! The view spawns the scene camera, the world meshes and the HUD camera.
//! After each run tick the present systems place the camera, rebuild the
//! world meshes, draw the HUD and send the sound requests.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Scene | [`SceneLayer::Minigame`] | Black clear, terrain, models, echoes, trails, lines |
//! | HUD | [`UiPlane::Minigame`] | Sprites, hull bar, target markers, red fade |
//!
//! # Projection
//!
//! The focal length sets the vertical field of view against a render height
//! of 224 pixels: `fov = 2 * atan(112 / focal)`. The near plane lies at 3
//! world units; the far plane starts at 65536 and shrinks during the end
//! swing. The screen shake shifts the projection by the run's shake offset
//! in pixels of the 640 by 480 frame.
//!
//! # Coordinate space
//!
//! The camera maps a world point to view axes (right, down, forward) as
//! `M * point + T`, so it sits at `-M^T * T`. View axes map to the Bevy
//! camera axes (right, up, back) through the world conversion `(x, -y, -z)`.

pub(crate) mod audio;
mod hud;
mod world;

use crate::{assets::SubmarineAssets, data, scene::SubmarineRun, sim::enemy::LockState};
use audio::{AudioWriters, WarningVoice};
use hud::{HudQuad, HudView};
use lifestream_fixed::Q12;
use lifestream_render::layer::{display_compositing, SceneLayer, UiPlane};
use lifestream_ui::{
    camera::{frame_camera, GameArea, UiFrame},
    LifestreamUi,
};
use world::{to_bevy, WorldView};

use bevy::{
    camera::{visibility::RenderLayers, SubCameraView},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
};
use lifestream_app::scene::{Scene, SceneCamera};
use std::mem;

/// Render height in pixels that the focal length relates to.
const RENDER_HEIGHT: f32 = 224.0;
/// Near plane in world units.
const NEAR: f32 = 3.0;
/// Frame height in pixels of the shake offset.
const FRAME_HEIGHT: f32 = 480.0;

/// Marks the scene camera.
#[derive(Component)]
pub(crate) struct SubmarineCamera;

/// Marks an entity that [`release`] despawns when the scene ends.
#[derive(Component)]
pub(crate) struct SubmarineEntity;

/// Returns the components that end the entity with the submarine scene.
pub(crate) fn scene_entity() -> impl Bundle {
    SubmarineEntity
}

/// Returns the render layer of the world meshes.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Returns the vertical field of view in radians of a focal length in pixels.
fn field_of_view(focal_length: i32) -> f32 {
    2.0 * (RENDER_HEIGHT * 0.5 / (focal_length.max(1) as f32)).atan()
}

/// Spawns the cameras and the world meshes.
pub(crate) fn spawn(
    commands: &mut Commands,
    scene: Scene,
    assets: &SubmarineAssets,
    meshes: &mut Assets<Mesh>,
) {
    commands.spawn((
        SubmarineCamera,
        Camera3d::default(),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        Camera {
            order: SceneLayer::Minigame.order(),
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: field_of_view(data::INITIAL_FOCAL_LENGTH),
            near: NEAR,
            far: 65536.0,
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

/// Places the scene camera, sets its projection and shifts it by the shake.
pub(crate) fn present_camera(
    If(run): If<Res<SubmarineRun>>,
    mut cameras: Query<(&mut Transform, &mut Projection, &mut Camera), With<SubmarineCamera>>,
) {
    let camera = &run.sim.camera;
    let m = camera.matrix;
    let row = |row: usize| {
        Vec3::new(
            f32::from(m[row * 3]),
            f32::from(m[row * 3 + 1]),
            f32::from(m[row * 3 + 2]),
        ) / 4096.0
    };
    let rotation = Mat3::from_cols(row(0), row(1), row(2)).transpose();
    let translation = Vec3::new(
        camera.translation[0] as f32,
        camera.translation[1] as f32,
        camera.translation[2] as f32,
    );
    let position = -(rotation.transpose() * translation);
    let transform = Transform {
        translation: to_bevy(position),
        rotation: Quat::from_mat3(&Mat3::from_cols(
            to_bevy(row(0)).normalize_or_zero(),
            -to_bevy(row(1)).normalize_or_zero(),
            -to_bevy(row(2)).normalize_or_zero(),
        )),
        scale: Vec3::ONE,
    };
    let shake = run.sim.shake_offset;
    for (mut camera_transform, mut projection, mut bevy_camera) in &mut cameras {
        *camera_transform = transform;
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = field_of_view(camera.focal_length);
            perspective.far = run.sim.far.max(NEAR + 1.0);
        }
        let view = bevy_camera
            .physical_viewport_size()
            .filter(|_| shake != [0, 0])
            .map(|size| {
                let scale = size.y as f32 / FRAME_HEIGHT;
                SubCameraView {
                    full_size: size,
                    offset: Vec2::new(-f32::from(shake[0]) * scale, -f32::from(shake[1]) * scale),
                    size,
                }
            });
        if bevy_camera.sub_camera_view != view {
            bevy_camera.sub_camera_view = view;
        }
    }
}

/// Rebuilds the world meshes.
pub(crate) fn present_world(
    If(run): If<Res<SubmarineRun>>,
    If(view): If<Res<WorldView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    world::sync(&view, &run.sim, &mut meshes);
}

/// Returns the target markers: center in HUD frame pixels, half side in
/// 640 by 480 pixels and color.
///
/// A marker shrinks with distance: `9 - clamp(distance / 100)` pixels with
/// distances beyond 500 units giving 1 pixel.
fn markers(run: &SubmarineRun) -> Vec<([f32; 2], f32, u32)> {
    let sim = &run.sim;
    if sim.outcome.ended() {
        return Vec::new();
    }
    let scale = 240.0 / (RENDER_HEIGHT * 0.5 / sim.camera.focal_length.max(1) as f32);
    let player = sim
        .player
        .position
        .map(|value| (Q12(value).floor() as i16) as f32);
    sim.enemies
        .iter()
        .filter(|enemy| enemy.lock != LockState::Unseen)
        .filter_map(|enemy| {
            let position = enemy
                .position
                .map(|value| (Q12(value).floor() as i16) as f32);
            let view = sim.to_view(position);
            if view[2] <= 0.0 {
                return None;
            }
            let distance = (0..3)
                .map(|axis| (position[axis] - player[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            let mut size = (distance / 100.0) as i32;
            size = size.max(1);
            if size > 5 {
                size = 8;
            }
            let x = 320.0 + view[0] / view[2] * scale + f32::from(sim.shake_offset[0]);
            let y = 240.0 + view[1] / view[2] * scale + f32::from(sim.shake_offset[1]);
            Some((
                [x / 2.0, y / 2.0],
                (9 - size) as f32,
                world::lock_color(&enemy.lock),
            ))
        })
        .collect()
}

/// Draws the HUD.
pub(crate) fn present_hud(
    mut commands: Commands,
    If(run): If<Res<SubmarineRun>>,
    If(assets): If<Res<SubmarineAssets>>,
    If(mut view): If<ResMut<HudView>>,
    mut ui: LifestreamUi,
    mut quads: Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    area: Res<GameArea>,
) {
    let markers = markers(&run);
    let margin = UiFrame::new(area.logical_size()).map_or(0.0, |frame| -frame.left());
    hud::sync(
        &mut commands,
        &mut view,
        &run.sim,
        &assets,
        &markers,
        &mut ui.meshes,
        &mut ui.materials,
        &mut quads,
        margin,
    );
}

/// Sends and drains the sound requests of the last tick.
pub(crate) fn present_audio(
    mut commands: Commands,
    If(mut run): If<ResMut<SubmarineRun>>,
    mut writers: AudioWriters,
    mut warning: Query<(Entity, &mut WarningVoice, Option<&mut AudioSink>)>,
) {
    audio::play(
        mem::take(&mut run.sim.sounds),
        &mut writers,
        &mut commands,
        &mut warning,
    );
}

/// Despawns the scene entities and drops the view resources when the scene
/// ends.
pub(crate) fn release(mut commands: Commands, entities: Query<Entity, With<SubmarineEntity>>) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<WorldView>();
    commands.remove_resource::<HudView>();
}
