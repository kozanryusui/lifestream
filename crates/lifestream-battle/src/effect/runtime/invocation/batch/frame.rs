//! Captures coordinate frames into invocation slots before dependent births.
//!
//! A frame combines a sampled origin with a heading, an offset and an optional
//! reach past the origin actor. Later operations of the batch and of later
//! batches read the frame through their anchors.

use super::{
    anchors::{AnchorSample, AnchorSampler, CapturedAnchors},
    PreparedOperation,
};
use crate::effect::recipe::{FrameHeading, FrameRecipe};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Captures a frame and stores it in the recipe's slot of the sampler's recipient branch.
pub(super) fn prepare(
    recipe: &FrameRecipe,
    sampler: &AnchorSampler,
    saved: &mut CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let actors = sampler.actors;
    let (origin, sample) = sampler.sample(&recipe.origin, saved, random)?;
    let origin = origin.anchor;
    // Facing and reach read the actor that supplied the origin point.
    let actor = match &sample {
        AnchorSample::ActorPoint { actor, .. } => actors.get(*actor).ok(),
        _ => None,
    };
    let rotation = match &recipe.heading {
        FrameHeading::Axis { toward, axis } => {
            let toward = sampler.sample(toward, saved, random)?.0.anchor;
            let axis = axis
                .try_normalize()
                .context("effect frame axis is degenerate")?;
            Quat::from_rotation_arc(
                Vec3::Z,
                if (toward - origin).dot(axis) < 0.0 {
                    -axis
                } else {
                    axis
                },
            )
        }
        FrameHeading::Toward(toward) => {
            let toward = sampler.sample(toward, saved, random)?.0.anchor;
            upright(
                ((toward - origin) * Vec3::new(1.0, 0.0, 1.0))
                    .try_normalize()
                    .context("effect frame target shares the origin's horizontal position")?,
            )
        }
        FrameHeading::Line(toward) => {
            let toward = sampler.sample(toward, saved, random)?.0.anchor;
            let direction = (toward - origin)
                .try_normalize()
                .context("effect frame target shares the origin's position")?;
            // Local X is horizontal and perpendicular to the direction, as for upright frames.
            let right = Vec3::new(direction.z, 0.0, -direction.x)
                .try_normalize()
                .context("effect frame line is vertical")?;
            Quat::from_mat3(&Mat3::from_cols(right, direction.cross(right), direction))
        }
        FrameHeading::Direction(direction) => upright(*direction),
        FrameHeading::Facing => {
            let (_, _, _, pose) = actor.context("effect frame facing requires an actor origin")?;
            upright(
                ((pose.current.rotation * Vec3::Z) * Vec3::new(1.0, 0.0, 1.0))
                    .try_normalize()
                    .context("effect frame actor facing is vertical")?,
            )
        }
        FrameHeading::FacingOf(anchor) => {
            let (_, facing) = sampler.sample(anchor, saved, random)?;
            let AnchorSample::ActorPoint { actor, .. } = facing else {
                bail!("effect frame facing anchor must sample an actor");
            };
            let (_, _, _, pose) = actors.get(actor).context("effect frame actor is absent")?;
            upright(
                ((pose.current.rotation * Vec3::Z) * Vec3::new(1.0, 0.0, 1.0))
                    .try_normalize()
                    .context("effect frame actor facing is vertical")?,
            )
        }
        FrameHeading::Point => {
            let AnchorSample::ActorPoint { actor, point } = &sample else {
                bail!("effect frame point heading requires an actor point origin");
            };
            let (points, _, _, _) = actors.get(*actor).context("effect frame actor is absent")?;
            let (_, rotation, _) = points
                .fixed_pose(point)
                .context("effect frame actor point is absent")?
                .to_scale_rotation_translation();
            ensure!(
                rotation.is_finite(),
                "effect frame point rotation is non-finite"
            );
            // Scaled actor points keep their unit rotation; frame offsets stay unscaled.
            rotation.normalize()
        }
    };
    let mut offset = recipe.offset;
    if let Some(reach) = &recipe.reach {
        let (_, extent, _, _) = actor.context("effect frame reach requires an actor origin")?;
        let extent = extent.context("effect frame actor extent is absent")?;
        offset.z += (extent.distance + reach.padding).min(reach.limit);
    }
    let mut translation = origin * recipe.axes + rotation * offset;
    if recipe.floor {
        translation.y = translation.y.max(0.0);
    }
    ensure!(
        translation.is_finite(),
        "effect frame position is non-finite"
    );
    saved.frames.insert(
        (sampler.recipient, recipe.slot),
        Transform {
            translation,
            rotation,
            scale: Vec3::ONE,
        },
    );
    Ok(PreparedOperation::Capture)
}

/// Turns local +Z toward a horizontal direction with a yaw, keeping world Y upright
/// also for the direction opposite to +Z.
fn upright(direction: Vec3) -> Quat {
    Quat::from_rotation_y(direction.x.atan2(direction.z))
}
