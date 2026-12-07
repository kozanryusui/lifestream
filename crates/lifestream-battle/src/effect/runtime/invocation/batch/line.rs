//! Binds line pool origins and samples their birth positions.
//!
//! Preparation resolves world anchors after actor publication. Submitted line
//! pools own aging, origin following and drawing.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    PreparedOperation,
};
use crate::effect::{
    line::LineOrigin,
    position::PositionBinding,
    recipe::{LineRecipe, LineSpace},
};

use anyhow::Result;
use rand::rngs::SmallRng;

/// Binds a line pool's origin and samples its birth position.
pub(super) fn prepare(
    recipe: &LineRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let origin = match &recipe.space {
        LineSpace::Anchor { anchor, follow } | LineSpace::Facing { anchor, follow } => {
            let (binding, first) = sampler.bind_position(anchor, saved, random, recipe.ticks())?;
            LineOrigin::Anchor {
                // Unfollowed origins keep their birth sample.
                binding: if *follow {
                    binding
                } else {
                    PositionBinding::Fixed(first)
                },
                rotation: anchors::orientation(anchor, saved, sampler.recipient)?,
                facing: matches!(recipe.space, LineSpace::Facing { .. }),
                previous: first,
                current: first,
            }
        }
        LineSpace::Span { from, to } => {
            let mut sample = |anchor| {
                sampler
                    .sample(anchor, saved, random)
                    .map(|(billboard, _)| billboard.anchor)
            };
            let from = sample(from)?;
            let to = sample(to)?;
            LineOrigin::Span { from, to }
        }
    };
    Ok(PreparedOperation::Lines {
        recipe: recipe.clone(),
        origin,
    })
}
