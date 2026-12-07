//! Binds trail sources and samples their initial world-space edges.
//!
//! Preparation resolves fixed captures and live sources after actor publication.
//! Submitted trail controllers own history sampling and drainage. Quad trails
//! also bind their texture and record their birth sample.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    EffectBindings, PreparedOperation,
};
use crate::effect::{position::PositionBinding, recipe::TrailPoint};
use crate::effect::{
    recipe::{QuadTrailRecipe, TrailRecipe, TrailSource},
    trail::{
        quads::{QuadTrailAnchor, QuadTrailBirth},
        TrailInput,
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Binds trail sources and samples their initial world-space edges.
pub(super) fn prepare(
    recipe: &TrailRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let recipe = recipe.clone();
    let (input, initial) = match &recipe.source {
        TrailSource::Edges { left, right } => {
            let (left, first) = sampler.bind_position(left, saved, random, recipe.ticks)?;
            let (right, second) = sampler.bind_position(right, saved, random, recipe.ticks)?;
            (TrailInput::Edges { left, right }, [first, second])
        }
        TrailSource::Radial {
            center,
            toward,
            radii,
            height,
            growth,
        } => {
            let center = sampler.sample(center, saved, random)?.0.anchor;
            let (toward, first) = sampler.bind_position(toward, saved, random, recipe.ticks)?;
            let direction = ((first - center) * Vec3::new(1.0, 0.0, 1.0))
                .try_normalize()
                .context("effect radial trail source shares the center's horizontal position")?;
            let base = center + Vec3::Y * *height;
            (
                TrailInput::Radial {
                    center,
                    toward,
                    radii: *radii,
                    height: *height,
                    growth: *growth,
                },
                [base + direction * radii.x, base + direction * radii.y],
            )
        }
        TrailSource::Center { anchor, width } => {
            let (point, first) = sampler.bind_position(anchor, saved, random, recipe.ticks)?;
            (
                TrailInput::Center {
                    point,
                    width: *width,
                },
                [first, first],
            )
        }
    };
    Ok(PreparedOperation::Trail {
        recipe,
        input,
        initial,
    })
}

/// Binds quad trail anchors and texture and records the birth sample.
pub(super) fn prepare_quads(
    recipe: &QuadTrailRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    let actors = sampler.actors;
    let mut bound = Vec::with_capacity(recipe.anchors.len());
    let mut sample = Vec::with_capacity(recipe.anchors.len());
    for anchor in &recipe.anchors {
        let (position, first) = sampler.bind_position(anchor, saved, random, recipe.samples)?;
        let birth = anchors::orientation(anchor, saved, sampler.recipient)?;
        let rotation = match &position {
            PositionBinding::Actor { entity, point, .. } => actors
                .get(*entity)
                .ok()
                .and_then(|(points, ..)| points.fixed_pose(point))
                .map(|pose| pose.to_scale_rotation_translation().1)
                .context("quad trail actor point is absent")?,
            _ => birth,
        };
        sample.push(TrailPoint {
            position: first,
            rotation,
        });
        bound.push(QuadTrailAnchor {
            position,
            rotation: birth,
        });
    }
    let texture = match &recipe.texture {
        Some(asset) => {
            let texture = bindings
                .textures
                .get(asset)
                .context("quad trail texture binding is absent")?;
            Some((texture.image.clone(), texture.size.as_vec2().recip()))
        }
        None => None,
    };
    Ok(PreparedOperation::QuadTrail(QuadTrailBirth {
        recipe: recipe.clone(),
        anchors: bound,
        sample,
        texture,
    }))
}
