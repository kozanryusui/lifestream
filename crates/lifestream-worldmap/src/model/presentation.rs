//! Publishes interpolated camera and actor transforms before Bevy animation.
//!
//! Logical actors remain authoritative. Render bindings identify model instances
//! and never control physical collision eligibility.

use super::{HighwindAppearance, ModelCatalog, WorldModel};
use crate::{
    angle,
    coordinates::{self, NearbyImage},
    render::{
        curvature_scale, TerrainScene, WorldProjection, WorldRenderView, WORLD_CURVATURE_CUTOFF,
        WORLD_FLIGHT_CURVATURE_REDUCTION, WORLD_FLIGHT_FOCAL_REDUCTION, WORLD_FOCAL_LENGTH,
    },
    session::WorldSimulation,
    WorldPhysicalEntity,
};
use lifestream_ui::camera::GameArea;

use bevy::{camera::CameraProjection, prelude::*};
use lifestream_state::HighwindModel;
use lifestream_vm_world::entity::EntityRef;

/// Connects a model instance to scene-owned physical state until despawned.
#[derive(Component)]
pub(crate) struct ActorBinding {
    /// Physical record whose pose drives this model instance.
    pub source: ActorSource,
    /// Logical model identity used when this hierarchy was created.
    pub model: WorldModel,
}

/// Identifies a script actor or Glacier guide pole in scene-owned physical state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActorSource {
    /// Stable script actor identity.
    Script(EntityRef),
    /// Glacier guide pole slot in 0..3.
    GlacierPole(usize),
    /// Rear propeller of the script actor that shows the original Highwind model.
    ///
    /// It draws with the Highwind's pose and visibility and samples the
    /// actor's propeller phase.
    HighwindTail(EntityRef),
}

impl ActorSource {
    /// Borrows the current physical pose of this model instance.
    pub fn actor<'a>(&self, simulation: &'a WorldSimulation) -> Option<&'a WorldPhysicalEntity> {
        match self {
            Self::Script(identity) | Self::HighwindTail(identity) => {
                simulation.actors.get(identity)
            }
            Self::GlacierPole(slot) => simulation.glacier_markers.get(*slot)?.as_ref(),
        }
    }

    /// Returns the logical model this source displays, or `None` when it shows nothing.
    ///
    /// A propeller source shows [`WorldModel::Tail`] while its actor shows the
    /// [`HighwindModel::Original`] Highwind.
    pub fn model(
        &self,
        simulation: &WorldSimulation,
        highwind: &HighwindModel,
    ) -> Option<WorldModel> {
        let model = self.actor(simulation)?.model?;
        match self {
            Self::HighwindTail(_) => (model == WorldModel::Highwind
                && highwind == &HighwindModel::Original)
                .then_some(WorldModel::Tail),
            Self::Script(_) | Self::GlacierPole(_) => Some(model),
        }
    }
}

/// Connects the scene camera to the world presentation schedule.
#[derive(Component)]
pub(crate) struct CameraBinding {
    /// Logical target size used before a window supplies live dimensions.
    pub size: UVec2,
    /// Whether camera-driven world curvature is displayed.
    pub curved: bool,
}

/// Interpolates a world position across seams without mutating its record.
pub(crate) fn position(previous: Vec3, current: Vec3, fraction: f32) -> Vec3 {
    let delta = coordinates::displacement(&previous, &current, NearbyImage::Display);
    coordinates::canonical(&Vec3::new(
        previous.x + delta.x * fraction,
        previous.y.lerp(current.y, fraction),
        previous.z + delta.y * fraction,
    ))
}

/// Publishes views and samples poses before animation evaluation and terrain bending.
pub fn present(
    fixed: Res<Time<Fixed>>,
    catalog: Res<ModelCatalog>,
    simulation: Res<WorldSimulation>,
    choice: Res<HighwindAppearance>,
    mut scene: ResMut<TerrainScene>,
    mut cameras: Query<(&CameraBinding, &mut Transform, &mut Projection), With<Camera>>,
    mut models: Query<
        (
            &ActorBinding,
            &mut Transform,
            &mut Visibility,
            &mut AnimationPlayer,
        ),
        Without<Camera>,
    >,
    area: Res<GameArea>,
) {
    // Render-only frames must observe pause changes before advancing texture time.
    scene.textures.clock.paused = !simulation.running();
    for (binding, mut camera, mut output) in &mut cameras {
        let Some(actor) = simulation
            .controlled
            .as_ref()
            .and_then(|id| simulation.actors.get(id))
        else {
            continue;
        };
        let fraction = if !simulation.running() {
            1.0
        } else {
            fixed.overstep_fraction()
        };
        let focus = position(actor.previous_position, actor.position, fraction);
        *camera = simulation.camera.view(fraction, focus.y);
        let offset = simulation
            .camera
            .previous
            .projection_offset
            .lerp(simulation.camera.current.projection_offset, fraction);
        let flight_blend = simulation
            .camera
            .previous
            .flight_blend
            .lerp(simulation.camera.current.flight_blend, fraction);
        let focal = WORLD_FOCAL_LENGTH - flight_blend * WORLD_FLIGHT_FOCAL_REDUCTION;
        let mut projection =
            WorldProjection::new(focal, Vec2::new(0.0, offset) + simulation.camera.shake);
        let size = Some(area.logical_size())
            .filter(|size| size.min_element() > 0.0)
            .unwrap_or(binding.size.as_vec2());
        projection.update(size.x, size.y);
        projection.visible_distance(scene.view_distance);
        scene.view = WorldRenderView::new(
            focus,
            &camera,
            binding.curved.then_some(
                WORLD_CURVATURE_CUTOFF - flight_blend * WORLD_FLIGHT_CURVATURE_REDUCTION,
            ),
            curvature_scale(size),
        );
        *output = Projection::custom(projection);
    }
    for (binding, mut transform, mut visibility, mut player) in &mut models {
        let Some(actor) = binding.source.actor(&simulation) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        // A rider on a chocobo draws with the carrier's pose and visibility.
        let carrier = match &binding.source {
            ActorSource::Script(identity) => simulation.carrier(identity),
            ActorSource::GlacierPole(_) | ActorSource::HighwindTail(_) => None,
        };
        let posed = carrier.unwrap_or(actor);
        let Some(assets) = binding
            .source
            .model(&simulation, &choice.highwind)
            .and_then(|id| catalog.select(&id, &choice.highwind))
        else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let fraction = if !simulation.running() {
            1.0
        } else {
            fixed.overstep_fraction()
        };
        let location = position(posed.previous_position, posed.position, fraction);
        let delta = coordinates::displacement(&scene.view.focus, &location, NearbyImage::Display);
        let relative = Vec3::new(
            delta.x,
            location.y - scene.view.focus.y + posed.render_offset,
            delta.y,
        );
        // The model material bends the vertices with the terrain curvature.
        transform.translation = relative;
        let heading =
            posed.previous_heading + angle::delta(posed.previous_heading, posed.heading) * fraction;
        let angles = posed
            .previous_display_angles
            .lerp(posed.display_angles, fraction);
        transform.rotation =
            Quat::from_euler(EulerRot::YXZ, heading + angles.y, angles.x, angles.z);
        *visibility = if actor.hidden || posed.hidden || posed.retained {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        let animation = match &binding.source {
            ActorSource::HighwindTail(_) => &actor.propeller,
            ActorSource::Script(_) | ActorSource::GlacierPole(_) => &actor.animation,
        };
        animation.sample(fraction, assets, &mut player);
    }
}
