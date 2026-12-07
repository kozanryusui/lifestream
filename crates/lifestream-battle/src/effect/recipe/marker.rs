//! Defines screen markers that follow an actor point in logical viewport pixels.
//!
//! A marker draws a texture region as a flat quad of fixed screen size beside
//! the projected position of an actor point. Its size and offset do not change
//! with the camera distance. The marker runtime owns the lifetime and the
//! per-frame projection.

use super::{EffectAnchor, TextureAssetId};
use crate::effect::asset::blend::EffectBlend;
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Draws a texture region beside an actor point for a finite number of battle frames.
#[derive(Clone, Debug)]
pub struct MarkerRecipe {
    /// Definition-owned anchor; it must sample an actor point, which the marker follows each rendered frame.
    pub anchor: EffectAnchor,
    /// Definition-owned standalone texture declared by the script.
    pub texture: TextureAssetId,
    /// Definition-owned texel rectangle in texture pixels, within the texture.
    pub texels: Rect,
    /// Definition-owned offset of the quad's top-left corner from the projected point.
    ///
    /// Units are logical viewport pixels of the 320 by 240 view; X grows right and Y grows down.
    pub offset: Vec2,
    /// Definition-owned positive quad size in logical viewport pixels.
    pub size: Vec2,
    /// Definition-owned choice to mirror the texel rectangle horizontally.
    pub mirror: bool,
    /// Definition-owned blend of the original element.
    pub blend: EffectBlend,
    /// Definition-owned opacity in `0..=1`, multiplied with texel alpha.
    pub alpha: f32,
    /// Definition-owned depth policy: [`ModelDepth::Disabled`] sorts with other
    /// transparent geometry by distance; [`ModelDepth::Overlay`] draws after it.
    pub depth: ModelDepth,
    /// Definition-owned lifetime in battle frames, in `1..=4096`.
    pub ticks: u16,
}

impl MarkerRecipe {
    /// Checks the lifetime, the screen geometry, the texel rectangle and the opacity.
    pub(super) fn check(&self) -> Result<()> {
        self.anchor.check()?;
        ensure!(
            (1..=4096).contains(&self.ticks),
            "screen marker lifetime is invalid"
        );
        ensure!(
            self.offset.is_finite() && self.size.is_finite() && self.size.min_element() > 0.0,
            "screen marker geometry is invalid"
        );
        ensure!(
            self.texels.min.is_finite()
                && self.texels.max.is_finite()
                && self.texels.min.min_element() >= 0.0
                && self.texels.width() > 0.0
                && self.texels.height() > 0.0,
            "screen marker texel rectangle is invalid"
        );
        ensure!(
            (0.0..=1.0).contains(&self.alpha),
            "screen marker opacity is invalid"
        );
        ensure!(
            matches!(self.depth, ModelDepth::Disabled | ModelDepth::Overlay),
            "screen marker depth policy is invalid"
        );
        Ok(())
    }
}
