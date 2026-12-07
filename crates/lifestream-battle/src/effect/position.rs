//! Samples birth-bound world positions for effect controllers.
//!
//! Invocation binding selects actor points or captures finite visual
//! paths. Fixed controllers read positions after actor publication. Captured
//! paths stay authoritative until their owner retires.

use crate::actor::{ModelPoints, PointPose};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Binds a fixed capture, actor point or finite path during controller playback.
pub(crate) enum PositionBinding {
    /// Keeps a captured world position.
    Fixed(
        /// Birth-captured finite position in Bevy world units.
        Vec3,
    ),
    /// Follows a birth-selected actor model point.
    Actor {
        /// Scene-owned actor whose fixed point publication supplies positions.
        entity: Entity,
        /// Birth-selected model point or weapon root.
        point: PointPose,
        /// Definition-owned offset in the point's local frame, in Bevy units that scale with the point.
        local: Vec3,
        /// Definition-owned choice to replace world Y with zero after sampling.
        ground: bool,
    },
    /// Follows positions captured from a named visual's finite path.
    Path(
        /// Birth-bound world positions in 15 Hz display order, starting at controller birth.
        Arc<[Vec3]>,
    ),
}

impl PositionBinding {
    /// Reads the source on an unpaused fixed update after actor publication.
    pub(crate) fn sample(&self, age: usize, actors: &Query<&ModelPoints>) -> Result<Vec3> {
        let value = match self {
            Self::Fixed(value) => *value,
            Self::Path(values) => values
                .get(age)
                .cloned()
                .context("effect position path has ended")?,
            Self::Actor {
                entity,
                point,
                local,
                ground,
            } => {
                let mut value = actors
                    .get(*entity)
                    .context("effect position actor is absent")?
                    .fixed_pose(point)
                    .context("effect position actor point is absent")?
                    .transform_point(*local);
                if *ground {
                    value.y = 0.0;
                }
                value
            }
        };
        ensure!(value.is_finite(), "effect position is non-finite");
        Ok(value)
    }

    /// Reads the live frame of an actor source after actor publication; other sources return `None`.
    ///
    /// The translation includes the local offset; rotation and scale are the
    /// point's world rotation and scale.
    pub(crate) fn frame(&self, actors: &Query<&ModelPoints>) -> Result<Option<Transform>> {
        let Self::Actor {
            entity,
            point,
            local,
            ..
        } = self
        else {
            return Ok(None);
        };
        let pose = actors
            .get(*entity)
            .context("effect position actor is absent")?
            .fixed_pose(point)
            .context("effect position actor point is absent")?;
        let (scale, rotation, _) = pose.to_scale_rotation_translation();
        let frame = Transform {
            translation: pose.transform_point(*local),
            rotation,
            scale,
        };
        ensure!(
            frame.translation.is_finite() && frame.rotation.is_finite() && frame.scale.is_finite(),
            "effect point frame is non-finite"
        );
        Ok(Some(frame))
    }

    /// Reads the live world rotation of an actor source; other sources return `None`.
    pub(crate) fn rotation(&self, actors: &Query<&ModelPoints>) -> Result<Option<Quat>> {
        let Self::Actor { entity, point, .. } = self else {
            return Ok(None);
        };
        let (_, rotation, _) = actors
            .get(*entity)
            .context("effect position actor is absent")?
            .fixed_pose(point)
            .context("effect position actor point is absent")?
            .to_scale_rotation_translation();
        ensure!(rotation.is_finite(), "effect rotation is non-finite");
        Ok(Some(rotation))
    }
}
