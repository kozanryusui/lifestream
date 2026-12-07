//! Binds particle force fields to captured frames and live actor points.
//!
//! Preparation converts frame-relative forces into Bevy world axes and samples
//! the initial force state. Fixed field updates follow the bound source after submission.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    PreparedOperation,
};
use crate::effect::{
    particle::field,
    position::PositionBinding,
    recipe::{EffectAnchor, FieldForce, FieldRecipe, FieldSlot, FieldVector},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Binds particle force fields to captured frames and live actor points.
pub(super) fn prepare(
    recipe: &FieldRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let actors = sampler.actors;
    let mut recipe = recipe.clone();
    let rotation = anchors::orientation(&recipe.anchor, saved, sampler.recipient)?;
    for phase in recipe.phases.to_mut() {
        for force in phase.forces.to_mut() {
            if let FieldForce::Uniform(vector) | FieldForce::Swirl(vector) = force {
                if let FieldVector::Frame(value) = vector {
                    *vector = FieldVector::World(rotation * *value);
                }
            }
        }
    }
    let mut source = None;
    let mut center = Vec3::ZERO;
    let mut basis = None;
    let ticks = recipe.source_ticks();
    if ticks > 0 {
        let (binding, initial) = sampler.bind_position(&recipe.anchor, saved, random, ticks)?;
        center = initial;
        if let PositionBinding::Actor { entity, point, .. } = &binding {
            basis = Some(
                actors
                    .get(*entity)
                    .context("effect field actor is absent")?
                    .0
                    .fixed_pose(point)
                    .context("effect field actor point is absent")?
                    .affine(),
            );
        }
        source = Some(binding);
    }
    let sample = field::sample(&recipe, 0, center, basis)?;
    Ok(PreparedOperation::Field {
        source,
        recipe,
        recipient: sampler.recipient,
        sample,
    })
}

/// Binds a live actor point that an existing field follows from its next update.
pub(super) fn source(
    slot: &FieldSlot,
    anchor: &EffectAnchor,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let (source, _) = sampler.bind_position(anchor, saved, random, 1)?;
    ensure!(
        matches!(source, PositionBinding::Actor { .. }),
        "effect field source requires a live actor point"
    );
    Ok(PreparedOperation::FieldSource {
        slot: *slot,
        source,
        recipient: sampler.recipient,
    })
}
