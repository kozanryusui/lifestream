//! Converts effect blends into effect materials.
//!
//! Definitions declare how each element blends as an [`EffectBlend`], or for
//! descriptor meshes as a [`MeshBlend`]; the asset loaders derive the Bevy
//! alpha mode, material alpha and subtraction here. Definitions cite the
//! original's descriptor flags next to the blend they select.
//!
//! # Fades
//!
//! The original fades an element by scaling its RGB toward black and keeps
//! alpha at `0xff`. Such a fade is a fade-out only while the element draws
//! additively; under [`EffectBlend::Half`] or [`EffectBlend::Opaque`] it
//! turns black, as in the original.
//!
//! | Variant | Bevy material |
//! | --- | --- |
//! | [`EffectBlend::Half`] | [`AlphaMode::Blend`] at alpha `0x80 / 0xff` |
//! | [`EffectBlend::Additive`], [`EffectBlend::Subtractive`] | [`AlphaMode::Add`] at alpha 1 |
//! | [`EffectBlend::Opaque`] | [`AlphaMode::Mask`] at 0.5, alpha 1; [`AlphaMode::Blend`] at alpha 1 without depth testing |
//! | [`MeshBlend::Source`] | Each group's own material blend |

use lifestream_render::model::{ModelDepth, ModelLightingMode, ModelMaterial};

use bevy::prelude::*;

/// Alpha of half blending, `0x80`.
const HALF_ALPHA: f32 = 128.0 / 255.0;

/// Selects how an effect element blends with the scene behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectBlend {
    /// Blends by source alpha at alpha `0x80`, so the element is half transparent.
    Half,
    /// Adds the element's color to the scene.
    Additive,
    /// Draws the element opaque; its transparent texels stay cut out.
    ///
    /// The original draws these elements in the scene pass, which blends by
    /// source alpha at vertex alpha `0xff` with an alpha test.
    Opaque,
    /// Subtracts the additive output from the target.
    ///
    /// PlayStation texture pages select it with page word bits `0x60` equal
    /// to `0x40`. The PC renderer ignores the page word
    /// and draws these elements additively; Lifestream keeps the PlayStation
    /// blend, because the PC result draws dark smoke as light.
    Subtractive,
}

impl EffectBlend {
    /// Returns the unlit effect material of this blend with an optional texture and a depth policy.
    ///
    /// Opaque elements draw with the opaque geometry and cut transparent
    /// texels. Elements that ignore depth must draw in order with the other
    /// effect elements, so opaque ones among them blend at full alpha,
    /// which gives the same pixels.
    pub(crate) fn material(
        &self,
        texture: Option<Handle<Image>>,
        depth: &ModelDepth,
    ) -> ModelMaterial {
        let (mode, alpha) = match self {
            Self::Half => (AlphaMode::Blend, HALF_ALPHA),
            Self::Additive | Self::Subtractive => (AlphaMode::Add, 1.0),
            Self::Opaque => match depth {
                ModelDepth::Disabled | ModelDepth::Overlay => (AlphaMode::Blend, 1.0),
                _ => (AlphaMode::Mask(0.5), 1.0),
            },
        };
        let mut material = ModelMaterial::new(mode, alpha, 0.0, texture);
        material.set_lighting_mode(ModelLightingMode::Unlit);
        material.depth = *depth;
        material.subtractive = matches!(self, Self::Subtractive);
        material
    }
}

/// Selects how a descriptor mesh blends: as a whole or per material.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshBlend {
    /// Draws every group with a fixed blend.
    Fixed(
        /// Definition-owned blend of every group.
        EffectBlend,
    ),
    /// Draws each group with its own material's blend.
    ///
    /// [`AlphaHalf`](lifestream_formats::MaterialBlendMode::AlphaHalf) draws [`EffectBlend::Half`],
    /// [`Disabled`](lifestream_formats::MaterialBlendMode::Disabled) draws [`EffectBlend::Opaque`] and the
    /// other modes draw [`EffectBlend::Additive`]. Whether the material sets
    /// its blend does not matter.
    Source,
}
