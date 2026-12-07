//! Positions shadow quads against the current terrain presentation view.
//!
//! The scene's physical actor supplies the ground sample and altitude. Material
//! ownership stays with the parent shadow module.
//!
//! The quad lies flat at the sampled ground height, lowered by the terrain
//! curvature drop at that point. Its yaw is the actor heading
//! plus four times the camera bank. Position, heading and bank interpolate
//! between fixed ticks as the model pose does, so the shadow stays under a
//! moving model. The original also adds a per-entity
//! heading offset; Lifestream has no source for that field and leaves it out.

use super::{definitions::ShadowDefinition, ShadowAssets, ShadowBinding};
use crate::{
    angle,
    coordinates::{self, NearbyImage},
    model::{animation::AnimationSelection, presentation, WorldModel},
    render::TerrainScene,
    session::WorldSimulation,
};

use bevy::prelude::*;
/// Ground-level shadow half-extent in world units before altitude scaling.
const BASE_HALF_EXTENT: i32 = 100;
/// Right shift that turns altitude into half-extent reduction: 64 world units per unit.
const HEIGHT_SHIFT: i32 = 6;

/// Updates ground position, model-specific atlas region, and altitude scale.
pub(crate) fn present(
    fixed: Res<Time<Fixed>>,
    simulation: Res<WorldSimulation>,
    terrain: Res<TerrainScene>,
    assets: Res<ShadowAssets>,
    mut shadows: Query<(&mut ShadowBinding, &Mesh3d, &mut Transform, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let fraction = if simulation.running() {
        fixed.overstep_fraction()
    } else {
        1.0
    };
    for (mut binding, mesh, mut transform, mut visibility) in &mut shadows {
        let Some(actor) = simulation.actors.get(&binding.identity) else {
            continue;
        };
        let Some(definition) = actor.model.as_ref().and_then(ShadowDefinition::for_model) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(hit) = &actor.terrain else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let allowed = definition.accepts(&hit.attributes.terrain);
        let pose_hidden = actor.model.as_ref().is_some_and(WorldModel::is_leader)
            && matches!(&actor.animation.selection, AnimationSelection::Forced(index) if (2..=5).contains(index));
        let height = (actor.position.y - hit.height) as i32;
        let base = BASE_HALF_EXTENT - (height >> HEIGHT_SHIFT);
        // Negative extents invert corners; hide them after their visual range.
        if actor.hidden
            || actor.retained
            || !allowed
            || pose_hidden
            || base <= 0
            || simulation.controlled.is_none()
        {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        let location = presentation::position(actor.previous_position, actor.position, fraction);
        let delta = coordinates::displacement(&terrain.view.focus, &location, NearbyImage::Display);
        let ground = Vec3::new(delta.x, hit.height - terrain.view.focus.y, delta.y);
        let drop = terrain.view.drop(ground);
        let heading =
            actor.previous_heading + angle::delta(actor.previous_heading, actor.heading) * fraction;
        let bank = simulation
            .camera
            .previous
            .bank
            .lerp(simulation.camera.current.bank, fraction);
        // Native yaw adds four times the camera bank (`0x1000` units per turn).
        let rotation = Quat::from_rotation_y(heading + 4.0 * bank);
        let [center_x, center_z] = definition.center;
        transform.translation =
            ground - Vec3::Y * drop + rotation * Vec3::new(center_x, 0.0, center_z);
        transform.rotation = rotation;
        let base = base as f32;
        let [width, depth] = [
            (base * definition.scale[0]).floor(),
            (base * definition.scale[1]).floor(),
        ];
        // Mutable mesh access re-uploads the mesh, so unchanged geometry skips it.
        let written = Some(([width, depth], definition.uv));
        if binding.written == written {
            continue;
        }
        let positions = [
            [-width, 0.0, -depth],
            [width, 0.0, -depth],
            [width, 0.0, depth],
            [-width, 0.0, -depth],
            [width, 0.0, depth],
            [-width, 0.0, depth],
        ];
        let [u, v, right, bottom] = definition.uv;
        let [u0, v0, u1, v1] = [
            u / assets.size.x,
            v / assets.size.y,
            right / assets.size.x,
            bottom / assets.size.y,
        ];
        // The atlas faces opposite actor forward, so its local UV basis is reversed.
        let uv = [[u1, v1], [u0, v1], [u0, v0], [u1, v1], [u0, v0], [u1, v0]];
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions.to_vec());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.to_vec());
            binding.written = written;
        }
    }
}

/// Identifies models with native shadow sprite variants.
pub(super) fn supported(model: &WorldModel) -> bool {
    ShadowDefinition::for_model(model).is_some()
}
