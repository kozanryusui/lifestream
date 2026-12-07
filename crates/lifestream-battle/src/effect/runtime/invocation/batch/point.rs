//! Samples point pool anchors at birth.
//!
//! Preparation resolves the world anchor after actor publication and keeps the
//! recipient for field slot resolution. Textured pools resolve their captured
//! image, which must exist from an earlier battle frame, or their standalone
//! effect texture. Submitted point pools own motion, retirement and drawing.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    BatchInputs, PreparedOperation,
};
use crate::effect::recipe::{PointImage, PointRecipe};

use anyhow::{Context, Result};
use rand::rngs::SmallRng;

/// Samples a point pool's anchor position and axes at birth.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare(
    recipe: &PointRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    inputs: &BatchInputs,
) -> Result<PreparedOperation> {
    let (captures, bindings, owner) = (inputs.capture_inputs, inputs.bindings, inputs.owner);
    let image = match recipe.texture.as_ref().map(|texture| &texture.image) {
        Some(PointImage::Capture(slot)) => Some(
            captures
                .resolve(owner, sampler.recipient, slot)?
                .texture
                .image
                .clone(),
        ),
        Some(PointImage::Texture(asset)) => Some(
            bindings
                .textures
                .get(asset)
                .context("point texture binding is absent")?
                .image
                .clone(),
        ),
        None => None,
    };
    let (_, origin) = sampler.bind_position(&recipe.anchor, saved, random, recipe.ticks())?;
    Ok(PreparedOperation::Points {
        recipe: recipe.clone(),
        origin,
        rotation: anchors::orientation(&recipe.anchor, saved, sampler.recipient)?,
        recipient: sampler.recipient,
        image,
    })
}
