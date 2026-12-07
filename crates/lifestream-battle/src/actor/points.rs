//! Publishes actor model points for fixed execution and interpolated presentation.
//!
//! Scene construction owns checked bindings to the actor placement and skeleton.
//! Fixed publication composes authoritative samples after motion playback.
//! Presentation publication reads the propagated render hierarchy. Missing entities
//! invalidate the corresponding pose list, so consumers cannot keep a stale point.
//! Both clocks include the stage track that carries the actor, so effects and
//! cameras anchored to model points follow the drawn model.

use crate::{
    actor::{placement::ActorRole, staging::pose::StageViews},
    arena::carry::StageCarriers,
    presentation::TransformSamples,
};

use bevy::{ecs::query::QueryFilter, prelude::*};
use log::error;

/// Binds model points to a scene-owned placement and joint hierarchy.
///
/// Scene construction produces the binding. Publication consumes it until model
/// teardown. Placement samples must use battle world coordinates; parents must
/// precede children in the point list.
#[derive(Component)]
pub(crate) struct PointBindings {
    /// Source-ordered points, including implicit motion root at zero.
    pub joints: Vec<PointJoint>,
    /// Scene-owned weapon root beneath placement; absence means no selected geometry.
    pub weapon: Option<Entity>,
}

/// Identifies the entity and parent of a source model point.
pub(crate) struct PointJoint {
    /// Scene-owned entity whose transform supplies this point.
    pub entity: Entity,
    /// Earlier point index; absence attaches to the actor placement.
    pub parent: Option<usize>,
}

/// Retains model-selected attachment indices throughout an actor instance.
#[derive(Component, Clone)]
pub(crate) struct ActorAttachments {
    /// Package-owned model-point indices; absent entries have no model point.
    pub selectors: [Option<usize>; 16],
}

/// Supplies world-space model-point poses for the current actor instance.
///
/// Fixed publication replaces logic poses after playback. Presentation publication
/// replaces visible poses after hierarchy propagation. Consumers select the clock
/// they need; either list becomes absent when its binding cannot be resolved.
#[derive(Component, Default)]
pub(crate) struct ModelPoints {
    /// Fixed-clock poses in Bevy battle world units, absent before publication or after invalidation.
    pub fixed: Option<Vec<GlobalTransform>>,
    /// Interpolated poses in Bevy battle world units, authoritative after hierarchy propagation.
    pub presented: Option<Vec<GlobalTransform>>,
    /// Fixed weapon pose in Bevy battle world units, absent when its binding cannot resolve.
    pub weapon_fixed: Option<GlobalTransform>,
    /// Interpolated weapon pose in Bevy battle world units, authoritative after propagation.
    pub weapon_presented: Option<GlobalTransform>,
    /// Fixed placement pose in Bevy battle world units, including active staging.
    ///
    /// Its translation is the actor's base position; absent before publication or after invalidation.
    pub placement_fixed: Option<GlobalTransform>,
    /// Fixed pose of the stage track that carries the actor, in Bevy battle world units.
    ///
    /// The fixed poses above include it. Identity without a carrier track.
    pub carrier_fixed: GlobalTransform,
}

/// Identifies a published actor pose selected at an effect birth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointPose {
    /// Selects a model point by its zero-based index, including the implicit motion root at zero.
    Joint(
        /// Birth-selected index within the published model-point list.
        usize,
    ),
    /// Selects the weapon root beneath actor placement.
    Weapon,
    /// Selects the actor placement, whose translation is the actor's base position.
    Placement,
}

impl ModelPoints {
    /// Returns the fixed-clock pose of a point; absence means the point is not published.
    pub(crate) fn fixed_pose(&self, point: &PointPose) -> Option<&GlobalTransform> {
        match point {
            PointPose::Joint(index) => self.fixed.as_ref()?.get(*index),
            PointPose::Weapon => self.weapon_fixed.as_ref(),
            PointPose::Placement => self.placement_fixed.as_ref(),
        }
    }
}

/// Publishes fixed model points of the models that the filter `F` selects.
///
/// The full publication (`F = ()`) runs after motion and staging samples and
/// before effect execution. A second full publication after effect invocation
/// adds the staging tracks that invocation births or cancels, so the points
/// match the rendered pose of that battle frame. Passes after a system that
/// moves only some placements, such as linked or camera-local models, filter to
/// those models; the points of the other models stay valid because their
/// samples and staging did not change since the last full publication.
///
/// Active staging overrides world placement while actor-owned samples remain
/// authoritative underneath. Track removal restores those samples at publication.
/// The poses compose with the latest sample of the stage track that carries the
/// actor, as its drawn model does.
/// Effect-owned models carry no [`ActorRole`] and publish without a carrier track.
pub(crate) fn publish_fixed<F: QueryFilter>(
    samples: Query<&TransformSamples>,
    staging: StageViews,
    carriers: Query<&StageCarriers>,
    mut models: Query<(Entity, &PointBindings, Option<&ActorRole>, &mut ModelPoints), F>,
) {
    let carriers = carriers.single().ok();
    for (entity, bindings, role, mut points) in &mut models {
        // Effect-owned models have no role and no carrier track.
        points.carrier_fixed = carriers
            .zip(role)
            .map(|(carriers, role)| match role {
                ActorRole::Party => carriers.party,
                ActorRole::Enemy => carriers.enemy,
            })
            .and_then(|track| samples.get(track).ok())
            .map(|track| GlobalTransform::from(track.current))
            .unwrap_or_default();
        let Ok(placement) = samples.get(entity) else {
            points.fixed = None;
            points.weapon_fixed = None;
            points.placement_fixed = None;
            continue;
        };
        let placement = match staging.sample(entity, 1.0) {
            Ok(Some(pose)) => points.carrier_fixed.mul_transform(pose),
            Ok(None) => points.carrier_fixed.mul_transform(placement.current),
            Err(failure) => {
                error!("Battle actor points unavailable: {failure:#}");
                points.fixed = None;
                points.weapon_fixed = None;
                points.placement_fixed = None;
                continue;
            }
        };
        points.placement_fixed = Some(placement);
        points.weapon_fixed = bindings
            .weapon
            .and_then(|entity| samples.get(entity).ok())
            .map(|sample| placement.mul_transform(sample.current));
        // The pose list of the previous publication is reused to avoid an allocation per pass.
        let mut poses = points.fixed.take().unwrap_or_default();
        poses.clear();
        for joint in &bindings.joints {
            let Ok(sample) = samples.get(joint.entity) else {
                break;
            };
            let parent = match joint.parent {
                Some(index) => {
                    let Some(parent) = poses.get(index) else {
                        break;
                    };
                    parent
                }
                None => &placement,
            };
            poses.push(parent.mul_transform(sample.current));
        }
        points.fixed = if poses.len() == bindings.joints.len() {
            Some(poses)
        } else {
            None
        };
    }
}

/// Publishes interpolated model points in PostUpdate after transform propagation.
pub(crate) fn publish_presented(
    transforms: Query<&GlobalTransform>,
    mut models: Query<(&PointBindings, &mut ModelPoints)>,
) {
    for (bindings, mut points) in &mut models {
        points.weapon_presented = bindings
            .weapon
            .and_then(|entity| transforms.get(entity).ok())
            .cloned();
        points.presented = bindings
            .joints
            .iter()
            .map(|joint| transforms.get(joint.entity).ok().cloned())
            .collect();
    }
}
