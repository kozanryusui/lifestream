//! Restores the world camera and creates its scene entity.
//!
//! Saved selectors initialize simulation before the first script pass. After
//! scripts place actors, the scene camera and render view use the same pose.

use super::{WorldCamera, WorldCameraMode};
use crate::{
    angle,
    model::presentation::CameraBinding,
    render::{
        curvature_scale, WorldProjection, WorldRenderView, WORLD_CURVATURE_CUTOFF,
        WORLD_FLIGHT_CURVATURE_REDUCTION, WORLD_FLIGHT_FOCAL_REDUCTION, WORLD_FOCAL_LENGTH,
        WORLD_VIEW_DISTANCE,
    },
    session::WorldSimulation,
    WorldArrival, WorldSceneEntity,
};
use anyhow::Result;
use bevy::{
    camera::{CameraProjection, ClearColorConfig},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_render::layer::display_compositing;
use lifestream_state::WorldSnapshot;

/// Render-target dimensions for the logical 4:3 world view, in pixels.
const RENDER_SIZE: UVec2 = UVec2::new(1280, 960);

/// Camera transform, projection, and terrain view for a new world scene.
#[derive(Resource)]
pub(crate) struct WorldCameraSetup {
    /// View sampled from the initialized camera and controlled actor, in world units.
    pub view: WorldRenderView,
    /// Physical camera transform in Bevy world axes.
    transform: Transform,
    /// Perspective projection for the logical world viewport.
    projection: WorldProjection,
}

/// Restores camera mode and yaw before the world script initializes actors.
pub(crate) fn restore(
    camera: &mut WorldCamera,
    arrival: &WorldArrival,
    saved: &WorldSnapshot,
) -> Result<()> {
    // An empty placement block has no earlier camera choice. Field entry starts
    // with close ground framing before the scene becomes visible.
    let first_world_entry = matches!(arrival, WorldArrival::Field { .. })
        && saved
            .entities
            .iter()
            .all(|entity| entity.x == 0 && entity.y == 0 && entity.z == 0);
    camera.mode = if first_world_entry {
        WorldCameraMode::Rotating
    } else {
        WorldCameraMode::from_saved(&saved.camera)
    };
    if matches!(
        arrival,
        WorldArrival::Field { destination: 0 }
            | WorldArrival::FamilyTransition { .. }
            | WorldArrival::Other { .. }
            | WorldArrival::Return { .. }
            | WorldArrival::Resume { .. }
    ) {
        camera.yaw(angle::from_native(f32::from(saved.yaw)), true);
    }
    Ok(())
}

/// Settles the initialized camera and derives its first terrain render view.
pub(crate) fn prepare(simulation: &mut WorldSimulation) -> WorldCameraSetup {
    simulation.camera.settle_initial_framing();
    let focus = simulation
        .controlled
        .as_ref()
        .and_then(|id| simulation.actors.get(id))
        .map_or(Vec3::ZERO, |actor| actor.position);
    simulation.camera.current.height = focus.y;
    simulation.camera.previous = simulation.camera.current.clone();
    simulation.snapshot();
    let focal =
        WORLD_FOCAL_LENGTH - simulation.camera.current.flight_blend * WORLD_FLIGHT_FOCAL_REDUCTION;
    let mut projection = WorldProjection::new(
        focal,
        Vec2::new(0.0, simulation.camera.current.projection_offset),
    );
    projection.update(RENDER_SIZE.x as f32, RENDER_SIZE.y as f32);
    projection.visible_distance(WORLD_VIEW_DISTANCE);
    let transform = simulation.camera.view(1.0, focus.y);
    let view = WorldRenderView::new(
        focus,
        &transform,
        Some(
            WORLD_CURVATURE_CUTOFF
                - simulation.camera.current.flight_blend * WORLD_FLIGHT_CURVATURE_REDUCTION,
        ),
        curvature_scale(RENDER_SIZE.as_vec2()),
    );
    WorldCameraSetup {
        view,
        transform,
        projection,
    }
}

/// Queues the terrain camera, which waits for world activation.
pub(crate) fn spawn(commands: &mut Commands, camera: &WorldCameraSetup) {
    commands.spawn((
        WorldSceneEntity::new(),
        SceneCamera {
            scene: Scene::World,
            ready: false,
        },
        Camera3d::default(),
        // The terrain pass draws over the sky camera's image in the shared texture.
        Camera {
            is_active: false,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        camera.transform,
        Projection::custom(camera.projection.clone()),
        Tonemapping::Linear,
        // Multisample terrain and model silhouettes without filtering their texels.
        display_compositing(),
        CameraBinding {
            size: RENDER_SIZE,
            curved: true,
        },
    ));
}
