//! Binds polygon pool origins and samples their birth positions.
//!
//! Preparation resolves world anchors after actor publication. Submitted
//! polygon pools own aging, origin following and drawing.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    PreparedOperation,
};
use crate::effect::{
    polygon::PolygonOrigin,
    position::PositionBinding,
    recipe::{PolygonRecipe, PolygonSpace},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Binds a polygon pool's origin and samples its birth position.
pub(super) fn prepare(
    recipe: &PolygonRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let (PolygonSpace::Anchor { anchor, follow } | PolygonSpace::Facing { anchor, follow }) =
        &recipe.space
    else {
        // View pools resolve their corners against the rendered camera and need no origin.
        return Ok(PreparedOperation::Polygons {
            recipe: recipe.clone(),
            origin: PolygonOrigin {
                binding: PositionBinding::Fixed(Vec3::ZERO),
                rotation: None,
                previous: Vec3::ZERO,
                current: Vec3::ZERO,
            },
        });
    };
    let (binding, first) = sampler.bind_position(anchor, saved, random, recipe.ticks())?;
    let origin = PolygonOrigin {
        // Unfollowed origins keep their birth sample.
        binding: if *follow {
            binding
        } else {
            PositionBinding::Fixed(first)
        },
        // Facing pools take the camera's axes on each render instead.
        rotation: match &recipe.space {
            PolygonSpace::Facing { .. } | PolygonSpace::View => None,
            PolygonSpace::Anchor { .. } => {
                Some(anchors::orientation(anchor, saved, sampler.recipient)?)
            }
        },
        previous: first,
        current: first,
    };
    Ok(PreparedOperation::Polygons {
        recipe: recipe.clone(),
        origin,
    })
}
