//! Defines Kujata's lightning graph and its ribbon appearance.
//!
//! The graph's growth, branching and perturbation follow the original's
//! record pool; scripts select the effect frame and the ribbon texture,
//! patterns, blend and depth.

use super::{FrameSlot, TextureAssetId, TextureFrames};
use crate::effect::asset::blend::EffectBlend;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};

/// Defines a lightning graph that grows in a captured effect frame.
#[derive(Clone, Debug)]
pub struct LightningRecipe {
    /// Definition-owned effect frame whose axes and origin place the graph.
    ///
    /// The frame must be captured before the graph starts.
    pub frame: FrameSlot,
    /// Definition-owned standalone texture; absence draws untextured ribbons.
    pub texture: Option<TextureAssetId>,
    /// Definition-owned full-image mapping or pixel-space quad patterns.
    ///
    /// Quad patterns need 32 entries: records select patterns 0 through 31.
    pub uv: TextureFrames,
    /// Definition-owned blend of the original element.
    pub blend: EffectBlend,
    /// Definition-owned depth policy for the graph's ribbon material.
    pub depth: ModelDepth,
}

impl LightningRecipe {
    /// Number of ribbon patterns that pool records select.
    pub const PATTERNS: usize = 32;

    /// Checks texture patterns before effect publication.
    pub(super) fn check(&self) -> Result<()> {
        if let TextureFrames::Quads(frames) = &self.uv {
            ensure!(
                frames.len() == Self::PATTERNS,
                "lightning UV patterns require 32 quads"
            );
            ensure!(
                self.texture.is_some(),
                "lightning pixel-space UVs require a texture"
            );
        }
        Ok(())
    }
}
