//! Binds the lightning texture and the effect frame of a graph birth.
//!
//! Preparation reads the captured frame and normalizes texture coordinates.
//! The submitted graph controller owns the pool and its retirement.

use super::{
    anchors::{AnchorSampler, CapturedAnchors},
    EffectBindings, PreparedOperation,
};
use crate::effect::{
    lightning::LightningBirth,
    recipe::{LightningRecipe, TextureFrames},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt, SeedableRng};
use std::sync::Arc;

/// Binds the lightning texture and frame and seeds the graph's random source.
pub(super) fn prepare(
    recipe: &LightningRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    let frame = *saved
        .frames
        .get(&(sampler.recipient, recipe.frame))
        .or_else(|| saved.frames.get(&(None, recipe.frame)))
        .context("lightning frame is not captured")?;
    let mut uv: Arc<[[Vec2; 4]]> = Arc::from([[Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE]]);
    let texture = if let Some(asset) = &recipe.texture {
        let texture = bindings
            .textures
            .get(asset)
            .context("lightning texture binding is absent")?;
        if let TextureFrames::Quads(frames) = &recipe.uv {
            ensure!(
                frames
                    .iter()
                    .flatten()
                    .all(|[u, v]| u32::from(*u) < texture.size.x && u32::from(*v) < texture.size.y),
                "lightning UV pixel exceeds its texture"
            );
            uv = Arc::from(
                frames
                    .iter()
                    .map(|frame| {
                        frame.map(|[u, v]| {
                            // Pixel centers normalize once using the selected image's dimensions.
                            (Vec2::new(f32::from(u), f32::from(v)) + Vec2::splat(0.5))
                                / texture.size.as_vec2()
                        })
                    })
                    .collect::<Vec<_>>(),
            );
        }
        Some(texture.image.clone())
    } else {
        None
    };
    if !matches!(recipe.uv, TextureFrames::Quads(_)) {
        // A full-image mapping serves every pattern.
        uv = Arc::from(vec![
            [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];
            LightningRecipe::PATTERNS
        ]);
    }
    Ok(PreparedOperation::Lightning(LightningBirth {
        recipe: recipe.clone(),
        frame,
        texture,
        uv,
        random: SmallRng::seed_from_u64(random.random()),
    }))
}
