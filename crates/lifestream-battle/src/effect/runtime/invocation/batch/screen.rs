//! Prepares screen markers and screen layers.
//!
//! Preparation checks texture regions against their bound textures, samples
//! anchors and normalizes texture coordinates. Submission starts the screen
//! controllers.

use super::{
    anchors::{self, AnchorSample, AnchorSampler, CapturedAnchors},
    EffectBindings, PreparedOperation,
};
use crate::effect::{
    marker::MarkerBirth,
    recipe::{MarkerRecipe, ScreenLayerRecipe, ScreenPlacement},
    screen_layer::{ScreenAnchor, ScreenLayerBirth},
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Binds a marker's actor point and texture region.
///
/// The texels must lie within the bound texture.
pub(super) fn marker(
    recipe: &MarkerRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    let texture = bindings
        .textures
        .get(&recipe.texture)
        .context("screen marker texture is absent")?;
    ensure!(
        recipe.texels.max.x <= texture.size.x as f32
            && recipe.texels.max.y <= texture.size.y as f32,
        "screen marker texels exceed their texture"
    );
    let (_, sample) = sampler.sample(&recipe.anchor, saved, random)?;
    let AnchorSample::ActorPoint { actor, point } = sample else {
        bail!("screen marker anchor must sample an actor point");
    };
    let size = texture.size.as_vec2();
    let (left, right) = if recipe.mirror {
        (recipe.texels.max.x, recipe.texels.min.x)
    } else {
        (recipe.texels.min.x, recipe.texels.max.x)
    };
    Ok(PreparedOperation::ScreenMarker(MarkerBirth {
        actor,
        point,
        image: texture.image.clone(),
        uv: Rect {
            min: Vec2::new(left, recipe.texels.min.y) / size,
            max: Vec2::new(right, recipe.texels.max.y) / size,
        },
        recipe: recipe.clone(),
    }))
}

/// Binds a screen layer's anchor and texture.
///
/// Every corner texel must lie within the bound texture.
pub(super) fn layer(
    recipe: &ScreenLayerRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    let texture = match &recipe.texture {
        Some(asset) => {
            let texture = bindings
                .textures
                .get(asset)
                .context("screen layer texture is absent")?;
            let size = texture.size.as_vec2();
            ensure!(
                recipe
                    .frames
                    .iter()
                    .flatten()
                    .flat_map(|quad| &quad.corners)
                    .all(|corner| corner.texel.cmple(size).all()),
                "screen layer texels exceed their texture"
            );
            Some((texture.image.clone(), size))
        }
        None => None,
    };
    let anchor = match &recipe.placement {
        ScreenPlacement::Fixed => None,
        ScreenPlacement::ViewAngles { anchor, .. }
        | ScreenPlacement::UprightRows { anchor, .. } => {
            let origin = sampler.sample(anchor, saved, random)?.0.anchor;
            Some(ScreenAnchor {
                origin,
                rotation: anchors::orientation(anchor, saved, sampler.recipient)?,
            })
        }
    };
    Ok(PreparedOperation::ScreenLayer(ScreenLayerBirth {
        recipe: recipe.clone(),
        anchor,
        texture,
    }))
}
