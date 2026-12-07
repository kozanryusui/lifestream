//! Binds mesh snapshots and prepares finite fragment births.
//!
//! Preparation freezes geometry or an invocation-owned visual pose after fixed
//! publication and samples the recipe's path sources. Fragment controllers
//! receive the bound image and captured shape.

use super::super::{
    anchors::{AnchorSampler, CapturedAnchors},
    BatchInputs, PreparedOperation,
};
use super::bind;
use crate::effect::{
    mesh::fragment,
    recipe::{FragmentRecipe, FragmentSnapshot, FragmentSource, FragmentSources, MeshSample},
    runtime::invocation::anchors,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Binds mesh snapshots and prepares finite fragment births.
pub(in crate::effect::runtime::invocation::batch) fn prepare(
    recipe: &FragmentRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    inputs: &BatchInputs,
) -> Result<PreparedOperation> {
    let (bindings, capture_inputs, graphs, owner, meshes) = (
        inputs.bindings,
        inputs.capture_inputs,
        inputs.graphs,
        inputs.owner,
        inputs.meshes,
    );
    let recipe = recipe.clone();
    let parts = bind(
        &recipe.mesh,
        &recipe.texture,
        sampler.recipient,
        owner,
        bindings,
        capture_inputs,
    )?;
    let (anchor, mut snapshot) = match &recipe.snapshot {
        FragmentSnapshot::Screen { offset, shape, .. } => {
            let mut sample = MeshSample::IDENTITY;
            sample.transform.translation = *offset;
            sample.shape = *shape;
            (Vec3::ZERO, sample)
        }
        FragmentSnapshot::Geometry {
            anchor,
            offset,
            shape,
        } => {
            let origin = sampler.sample(anchor, saved, random)?.0.anchor;
            let mut sample = MeshSample::IDENTITY;
            let frame = anchors::orientation(anchor, saved, sampler.recipient)?;
            sample.transform.translation = frame * *offset;
            sample.transform.rotation = frame;
            sample.shape = *shape;
            (origin, sample)
        }
        FragmentSnapshot::Visual { slot } => {
            let visual = saved
                .visuals
                .get(&(sampler.recipient, *slot))
                .or_else(|| saved.visuals.get(&(None, *slot)))
                .context("fragment visual snapshot is absent")?;
            let age = saved.age.saturating_sub(visual.birth) as usize;
            let sample = visual
                .samples
                .get(age)
                .or_else(|| visual.samples.last())
                .context("fragment visual has no poses")?
                .clone();
            (visual.origin, sample)
        }
    };
    snapshot.transform.scale *= recipe.scale;
    let sources = match &recipe.sources {
        Some(FragmentSources::Lightning) => {
            let owned = graphs
                .iter()
                .filter(|(_, parent)| parent.parent() == owner)
                .map(|(graph, _)| graph);
            let transform = &snapshot.transform;
            ensure!(
                transform.scale.is_finite() && transform.scale.cmpgt(Vec3::ZERO).all(),
                "fragment source snapshot scale is invalid"
            );
            let mut sources = Vec::new();
            for owned in owned {
                for (pattern, world) in owned.endpoints() {
                    // World points return to mesh-local axes before the snapshot transform.
                    let position = transform.rotation.inverse()
                        * (world - anchor - transform.translation)
                        / transform.scale;
                    ensure!(
                        position.is_finite(),
                        "fragment source position is non-finite"
                    );
                    sources.push(FragmentSource { position, pattern });
                }
            }
            sources
        }
        Some(FragmentSources::Offsets(offsets)) => {
            let transform = &snapshot.transform;
            ensure!(
                transform.scale.is_finite() && transform.scale.cmpgt(Vec3::ZERO).all(),
                "fragment source snapshot scale is invalid"
            );
            let mut sources = Vec::with_capacity(offsets.len());
            for offset in offsets.iter() {
                // World offsets from the snapshot origin return to mesh-local axes and units.
                let position = transform.rotation.inverse() * *offset / transform.scale;
                ensure!(position.is_finite(), "fragment source offset is non-finite");
                sources.push(FragmentSource {
                    position,
                    pattern: 0,
                });
            }
            sources
        }
        Some(FragmentSources::Values(values)) => values
            .iter()
            .map(|value| FragmentSource {
                position: *value,
                pattern: 0,
            })
            .collect(),
        None => Vec::new(),
    };
    Ok(PreparedOperation::Fragments(fragment::prepare(
        &recipe, &parts, anchor, &snapshot, meshes, &sources, random,
    )?))
}
