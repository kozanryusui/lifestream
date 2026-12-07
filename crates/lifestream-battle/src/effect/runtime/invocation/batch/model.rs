//! Binds auxiliary models and samples their finite world-space motion.
//!
//! Anchor-axis pose lists convert to world poses at birth; camera-view pose
//! lists stay camera-local for fixed placement. Shading and hidden windows pass
//! to the model unchanged.
//! Preparation marks model slots pending so later operations cannot read poses
//! before fixed publication. Submission installs the new model hierarchy.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors, ModelBinding},
    EffectBindings, PreparedOperation,
};
use crate::{
    actor::auxiliary::{AuxiliaryGroups, AuxiliaryHide, AuxiliaryPlayback, AuxiliaryShade},
    effect::{
        motion,
        recipe::{ModelGroups, ModelRecipe, ModelSlot},
    },
};
use lifestream_formats::battle::StreamSlot;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{num::NonZeroU8, sync::Arc};

/// Binds auxiliary models and samples their finite world-space motion.
pub(super) fn prepare(
    recipe: &ModelRecipe,
    sampler: &AnchorSampler,
    saved: &mut CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    let model = bindings
        .models
        .get(&recipe.asset)
        .context("effect model binding is absent")?
        .clone();
    // A package without an actor program plays its initial motion and ignores the stream.
    if let Some(scripts) = model.animation.program.as_ref() {
        ensure!(
            matches!(
                scripts.streams.get(usize::from(recipe.stream)),
                Some(StreamSlot::Entry { .. })
            ),
            "effect model stream {} is absent or empty",
            recipe.stream
        );
    }
    let recipe = recipe.clone();
    let (anchor, _) = sampler.sample(&recipe.anchor, saved, random)?;
    let frame = anchors::orientation(&recipe.anchor, saved, sampler.recipient)?;
    // Anchor axes turn the local pose; the sampled anchor then places it in the world.
    let place = |local: &Transform| Transform {
        translation: frame * local.translation + anchor.anchor,
        rotation: frame * local.rotation,
        scale: local.scale,
    };
    let pose = place(&recipe.transform);
    let samples = if recipe.view {
        // Camera-local poses compose with the camera view on every battle frame.
        recipe.poses.iter().cloned().collect::<Arc<[Transform]>>()
    } else if !recipe.poses.is_empty() {
        recipe.poses.iter().map(place).collect::<Arc<[Transform]>>()
    } else if let Some(path) = &recipe.motion {
        let (target, _) = sampler.sample(&path.target, saved, random)?;
        let duration: usize = path
            .phases
            .iter()
            .map(|phase| usize::from(phase.ticks))
            .sum();
        let mut samples = vec![pose; duration];
        motion::apply(path, anchor.anchor, target.anchor, samples.iter_mut())?;
        if let Some(turn) = &recipe.turn {
            for sample in samples.iter_mut().skip(usize::from(turn.tick)) {
                sample.rotation = turn.rotation * sample.rotation;
            }
        }
        Arc::from(samples)
    } else {
        Arc::from([pose])
    };
    let key = (sampler.recipient, recipe.slot);
    let previous = match saved.models.remove(&key) {
        Some(ModelBinding::Live(entity)) => Some(entity),
        Some(ModelBinding::Pending(previous)) => previous,
        None => None,
    };
    saved.models.insert(key, ModelBinding::Pending(previous));
    Ok(PreparedOperation::Model {
        slot: recipe.slot,
        model,
        playback: AuxiliaryPlayback {
            stream: recipe.stream,
            ticks: recipe.ticks,
            samples,
            view: recipe.view,
            vanish: NonZeroU8::new(recipe.vanish),
            shades: recipe
                .shades
                .iter()
                .map(|shade| AuxiliaryShade {
                    tint: shade.tint,
                    additive: shade.additive,
                })
                .collect(),
            frozen: recipe.frozen.iter().cloned().collect(),
            hidden: recipe
                .hidden
                .iter()
                .map(|hide| AuxiliaryHide {
                    ages: hide.ages.clone(),
                    groups: match &hide.groups {
                        ModelGroups::All => AuxiliaryGroups::All,
                        ModelGroups::Textured(ordinals) => AuxiliaryGroups::Textured(ordinals),
                    },
                })
                .collect(),
        },
        recipient: sampler.recipient,
    })
}

/// Marks a model slot pending so that its hierarchy cancels when the batch submits.
pub(super) fn remove(
    slot: &ModelSlot,
    recipient: Option<usize>,
    saved: &mut CapturedAnchors,
) -> Result<PreparedOperation> {
    let binding = saved
        .models
        .get_mut(&(recipient, *slot))
        .context("effect model slot is absent")?;
    if let ModelBinding::Live(entity) = binding {
        *binding = ModelBinding::Pending(Some(*entity));
    }
    Ok(PreparedOperation::RemoveModel {
        slot: *slot,
        recipient,
    })
}
