//! Presents the bike simulation with Bevy entities.
//!
//! The view spawns the scene cameras, the road meshes, the backdrop, the HUD
//! and, through [`models`], the scenery and actor models. After each
//! simulation frame the present systems copy the simulation state into these
//! entities and send the sound requests.
//!
//! # Coordinate space
//!
//! The simulation uses PSX world units with Y down. Bevy positions are the
//! same units with Y and Z negated: `(x, -y, -z)`. Rotations convert as
//! `S * R * S` with `S = diag(1, -1, -1)`.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Backdrop | [`SceneLayer::MinigameBackdrop`] | Backdrop layers around the eye |
//! | Scene | [`SceneLayer::Minigame`] | Road, scenery, actors and sparks |
//! | HUD | [`UiPlane::Minigame`] | Party bars or scores, messages and the fade |

pub(crate) mod audio;
mod hud;
pub(crate) mod models;
mod road;

use crate::{
    assets::BikeAssets,
    scene::{bike_scene, BikeRun},
    sim::{BikeSim, Mat3 as SimMat3, Placement, RING},
};
use audio::AudioWriters;
use hud::HudView;
use lifestream_render::{
    layer::{display_compositing, SceneLayer, UiPlane},
    model::ModelMaterial,
};
use lifestream_ui::camera::frame_camera;
use models::{ActorAccess, ModelViews};

use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    math::IVec3,
    prelude::*,
};
use lifestream_app::scene::{Scene, SceneCamera};
use std::mem;

/// Vertical field of view of the scene cameras in degrees.
const FIELD_OF_VIEW: f32 = 56.15;
/// Near plane of the scene cameras in world units.
const NEAR: f32 = 50.0;
/// Far plane of the scene cameras in world units.
const FAR: f32 = 40_000.0;
/// Upward offset of the backdrop from the eye in view space, in world units.
const BACKDROP_LIFT: f32 = 1200.0;

/// Marks a scene camera; both cameras share the eye and the projection.
#[derive(Component)]
pub(crate) struct BikeCamera;

/// Marks a backdrop layer by its index in [`BikeAssets::backdrop`] and [`BikeSim::backdrop`].
#[derive(Component)]
pub(crate) struct BackdropLayer(usize);

/// Holds the road mesh handles by texture index.
#[derive(Resource)]
pub(crate) struct RoadMeshes {
    /// Floor meshes by road style.
    floors: Vec<Handle<Mesh>>,
    /// Wall meshes by wall texture index.
    walls: Vec<Handle<Mesh>>,
    /// Generated slice count of the last rebuild; [`None`] before the first rebuild.
    built: Option<i32>,
}

/// Returns the components that end with the bike scene.
pub(crate) fn scene_entity() -> impl Bundle {
    DespawnOnExit(bike_scene())
}

/// Returns the render layer of the road, scenery, actors and sparks.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Converts a PSX world position to Bevy world axes.
pub(crate) fn to_bevy(position: IVec3) -> Vec3 {
    Vec3::new(
        position.x as f32,
        -(position.y as f32),
        -(position.z as f32),
    )
}

/// Converts a PSX rotation matrix to a Bevy rotation.
fn rotation(matrix: &SimMat3) -> Quat {
    let mirror = Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));
    Quat::from_mat3(&(mirror * matrix.to_float() * mirror)).normalize()
}

/// Converts a PSX placement to a Bevy transform.
pub(crate) fn transform(placement: &Placement) -> Transform {
    Transform::from_translation(to_bevy(placement.position))
        .with_rotation(rotation(&placement.angles.matrix()))
}

/// Spawns the cameras, the road, the backdrop and the HUD of a run.
pub(crate) fn spawn(
    commands: &mut Commands,
    scene: Scene,
    assets: &BikeAssets,
    sim: &BikeSim,
    meshes: &mut Assets<Mesh>,
) {
    for layer in [SceneLayer::MinigameBackdrop, SceneLayer::Minigame] {
        commands.spawn((
            BikeCamera,
            Camera3d::default(),
            SceneCamera {
                scene: scene.clone(),
                ready: true,
            },
            Camera {
                order: layer.order(),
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
            RenderLayers::layer(layer.id()),
            Transform::default(),
            scene_entity(),
        ));
    }
    commands.spawn((
        frame_camera(UiPlane::Minigame),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        scene_entity(),
    ));
    let mut road_mesh = |material: &Handle<ModelMaterial>| {
        let mesh = meshes.add(road::empty_mesh());
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            scene_layer(),
            scene_entity(),
        ));
        mesh
    };
    let floors = assets.floors.iter().map(&mut road_mesh).collect();
    let walls = assets.walls.iter().map(&mut road_mesh).collect();
    commands.insert_resource(RoadMeshes {
        floors,
        walls,
        built: None,
    });
    for (index, model) in assets.backdrop.iter().enumerate() {
        let Some(model) = model else {
            continue;
        };
        let entity = models::spawn_rigid(
            commands,
            model,
            Transform::default(),
            None,
            RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        );
        commands
            .entity(entity)
            .insert((BackdropLayer(index), Visibility::Hidden));
    }
    let hud = hud::spawn(commands, assets, &sim.mode);
    commands.insert_resource(hud);
    commands.insert_resource(ModelViews {
        scenery: vec![Vec::new(); RING],
        ..ModelViews::default()
    });
}

/// Rebuilds the road meshes after the ring generated new slices.
///
/// Slices keep their world positions until the ring replaces them, so an
/// unchanged generated count keeps the meshes.
pub(crate) fn present_road(
    If(run): If<Res<BikeRun>>,
    If(mut road_meshes): If<ResMut<RoadMeshes>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if road_meshes.built == Some(run.sim.road.generated) {
        return;
    }
    road_meshes.built = Some(run.sim.road.generated);
    road::rebuild(
        &run.sim.road,
        &road_meshes.floors,
        &road_meshes.walls,
        &mut meshes,
    );
}

/// Updates the scenery, actor and spark models.
pub(crate) fn present_models(
    mut commands: Commands,
    If(run): If<Res<BikeRun>>,
    If(assets): If<Res<BikeAssets>>,
    If(mut views): If<ResMut<ModelViews>>,
    mut access: ActorAccess,
) {
    models::sync_scenery(&mut commands, &mut views, &run.sim, &assets);
    models::sync_actors(&mut commands, &mut views, &run.sim, &assets, &mut access);
    models::sync_sparks(&mut commands, &mut views, &run.sim, &assets);
}

/// Places the scene cameras and shows the visible backdrop layers around the eye.
pub(crate) fn present_camera(
    If(run): If<Res<BikeRun>>,
    mut cameras: Query<&mut Transform, (With<BikeCamera>, Without<BackdropLayer>)>,
    mut layers: Query<(&BackdropLayer, &mut Transform, &mut Visibility), Without<BikeCamera>>,
) {
    let camera = &run.sim.camera;
    let eye = to_bevy(camera.eye);
    let target = to_bevy(camera.target);
    let up = to_bevy(camera.up).normalize_or(Vec3::Y);
    let view = Transform::from_translation(eye).looking_at(target, up);
    for mut transform in &mut cameras {
        *transform = view;
    }
    let lift = view.rotation * Vec3::new(0.0, BACKDROP_LIFT, 0.0);
    for (layer, mut transform, mut visibility) in &mut layers {
        transform.translation = eye + lift;
        *visibility = if run.sim.backdrop.get(layer.0).copied().unwrap_or(false) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Updates the HUD sprites.
pub(crate) fn present_hud(
    If(run): If<Res<BikeRun>>,
    If(view): If<Res<HudView>>,
    mut sprites: Query<(&mut Sprite, &mut Transform, &mut Visibility)>,
) {
    hud::sync(&view, &run.sim, &mut sprites);
}

/// Sends and drains the sound requests of the last simulation frame.
pub(crate) fn present_audio(If(mut run): If<ResMut<BikeRun>>, mut writers: AudioWriters) {
    audio::play(mem::take(&mut run.sim.sounds.cues), &mut writers);
}

/// Drops the view resources when the scene ends.
pub(crate) fn release(mut commands: Commands) {
    commands.remove_resource::<RoadMeshes>();
    commands.remove_resource::<ModelViews>();
    commands.remove_resource::<HudView>();
}
