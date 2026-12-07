//! Converts the world map's render-request blend modes into Bevy blend settings.
//!
//! The original selects a world render stream's blend with a render-request
//! blend mode when it creates the stream. Each world map drawing site declares
//! that mode as a [`WorldBlend`] and takes its Bevy alpha mode, 2D blend state
//! and source alpha from here.
//!
//! | Mode | Variant | Source factor | Destination factor | Users |
//! | --- | --- | --- | --- | --- |
//! | 0 | [`WorldBlend::Half`] | alpha `0x80` | `1 - 0x80` | DFX particles, shadows |
//! | 1 | [`WorldBlend::Additive`] | alpha `0x80` | 1 | DFX particles, clouds and Meteor, Glacier snow |
//! | 4 | [`WorldBlend::Opaque`] | 1 | 0, texels with alpha 0 cut | Terrain, Midgar Zolom |
//!
//! No world DFX descriptor uses mode 3.

use bevy::{
    prelude::*,
    render::render_resource::{BlendComponent, BlendFactor, BlendOperation, BlendState},
};

/// Selects a world drawing's blend by the original's render-request mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorldBlend {
    /// Mode 0: source-alpha blending at alpha `0x80`.
    Half,
    /// Mode 1: adds the source scaled by alpha `0x80`.
    Additive,
    /// Mode 4: opaque drawing that cuts transparent texels.
    Opaque,
}

impl WorldBlend {
    /// Returns the source alpha `0x80` of modes 0 and 1, normalized to `0..=1`.
    ///
    /// Materials of [`WorldBlend::Half`] and [`WorldBlend::Additive`] multiply
    /// their color alpha by this value.
    pub(crate) const SOURCE_ALPHA: f32 = 128.0 / 255.0;

    /// Returns the alpha mode of a 3D material with this blend.
    pub(crate) fn alpha_mode(&self) -> AlphaMode {
        match self {
            Self::Half => AlphaMode::Blend,
            Self::Additive => AlphaMode::Add,
            Self::Opaque => AlphaMode::Mask(0.5),
        }
    }

    /// Returns the color target blend state of a 2D material with this blend.
    ///
    /// [`WorldBlend::Opaque`] returns [`None`], which writes the source.
    pub(crate) fn blend_state(&self) -> Option<BlendState> {
        match self {
            Self::Half => Some(BlendState::ALPHA_BLENDING),
            Self::Additive => Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent::OVER,
            }),
            Self::Opaque => None,
        }
    }
}
