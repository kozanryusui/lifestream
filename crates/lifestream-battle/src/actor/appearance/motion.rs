//! Applies persistent presentation offsets to actor animation hierarchies.
//!
//! Appearance workers mutate actor-owned offsets. Fixed publication composes them
//! with body joints and the weapon root after motion sampling and before model points.
//! Offsets survive worker retirement until another presentation owner changes them.

use crate::{actor::points::PointBindings, presentation::TransformSamples};

use bevy::prelude::*;

/// Retains appearance displacement and rotation independently of actor placement.
#[derive(Component, Default)]
pub(crate) struct ActorMotionOffset {
    /// Worker-owned joint-local displacement in Bevy battle units.
    pub translation: Vec3,
    /// Worker-owned Euler rotation increments in radians around Bevy model axes.
    pub rotation: Vec3,
}

/// Applies offsets after motion and appearance updates in [`FixedUpdate`].
///
/// Motion sampling must replace current joint poses before this runs once per tick.
/// Previous samples already include the preceding offset. Body joints and the
/// weapon root receive Euler increments before attachment publication. Translation
/// affects animation roots and joints with a parent bone. Logical placement and
/// formation facing remain authoritative under their placement owners.
pub(crate) fn publish(
    actors: Query<(&ActorMotionOffset, &PointBindings)>,
    mut samples: Query<&mut TransformSamples>,
) {
    for (offset, points) in &actors {
        if offset.translation == Vec3::ZERO && offset.rotation == Vec3::ZERO {
            continue;
        }
        let joints = points
            .joints
            .iter()
            .enumerate()
            .map(|(index, joint)| {
                // Forest roots rotate with the offsets; translation starts at roots and parented bones.
                (
                    joint.entity,
                    index == 0 || joint.parent.is_some_and(|parent| parent > 0),
                )
            })
            .chain(points.weapon.map(|weapon| (weapon, true)));
        for (joint, translate) in joints {
            let Ok(mut pose) = samples.get_mut(joint) else {
                continue;
            };
            // Presentation composes model-axis Euler increments with the sampled joint rotation.
            // Native angles convert through (x,-y,-z) before entering this owner.
            let (y, x, z) = pose.current.rotation.to_euler(EulerRot::YXZ);
            pose.current.rotation = Quat::from_euler(
                EulerRot::YXZ,
                y + offset.rotation.y,
                x + offset.rotation.x,
                z + offset.rotation.z,
            );
            if translate {
                pose.current.translation += offset.translation;
            }
        }
    }
}
