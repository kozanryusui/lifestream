//! Follows world positions selected when a trail starts.
//!
//! Invocation binding captures fixed positions and resolves actor point indices
//! or visual paths. Fixed trail updates read those sources after actor publication.
//! Radial sources orient a fixed-radius span by the source's direction from a
//! captured center.
//! Missing or exhausted sources report an error to the controller.

use crate::{actor::ModelPoints, effect::position::PositionBinding};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Supplies birth-bound sources for the trail's fixed history.
pub(crate) enum TrailInput {
    /// Follows two world-space edges.
    Edges {
        /// Birth-bound source for the left edge.
        left: PositionBinding,
        /// Birth-bound source for the right edge.
        right: PositionBinding,
    },
    /// Follows a world-space centerline with camera-facing width.
    Center {
        /// Birth-bound source for the centerline.
        point: PositionBinding,
        /// Definition-owned width in Bevy world units, positive.
        width: f32,
    },
    /// Follows a horizontal radial span around a fixed center.
    Radial {
        /// Birth-captured center in Bevy world units.
        center: Vec3,
        /// Birth-bound source whose horizontal direction from `center` orients the span.
        toward: PositionBinding,
        /// Definition-owned inner and outer radii in Bevy world units.
        radii: Vec2,
        /// Definition-owned world-Y offset from `center` in Bevy units, positive upward.
        height: f32,
        /// Definition-owned inner and outer outward movement per battle frame, in Bevy world units.
        growth: Vec2,
    },
}

impl TrailInput {
    /// Samples the two edges or duplicates the center position for geometry expansion.
    pub(super) fn sample(&self, age: u16, actors: &Query<&ModelPoints>) -> Result<[Vec3; 2]> {
        match self {
            Self::Edges { left, right } => Ok([
                left.sample(usize::from(age), actors)?,
                right.sample(usize::from(age), actors)?,
            ]),
            Self::Center { point, .. } => {
                let value = point.sample(usize::from(age), actors)?;
                Ok([value, value])
            }
            Self::Radial {
                center,
                toward,
                radii,
                height,
                ..
            } => {
                let direction = ((toward.sample(usize::from(age), actors)? - *center)
                    * Vec3::new(1.0, 0.0, 1.0))
                .try_normalize()
                .context("effect radial trail source shares the center's horizontal position")?;
                let base = *center + Vec3::Y * *height;
                Ok([base + direction * radii.x, base + direction * radii.y])
            }
        }
    }
}
