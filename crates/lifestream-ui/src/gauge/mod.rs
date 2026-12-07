//! Horizontal menu gauge primitives live here.
//!
//! Menu renderers provide a logical width and a semantic palette. The toolkit
//! draws background and fill geometry and advances full-Limit color cycles in
//! real time without owning domain values.

use lifestream_app::state::AppState;

mod effect;
pub(super) mod material;

use super::{
    atlas::{UiAtlasSprite, UiAtlasUv, UiPaletteSprite},
    draw::UiDrawTarget,
    geometry::{LogicalUiPoint, UiPointCoordinates, UiPointLowRes},
    gradient::{argb_channels, UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    LifestreamUi,
};
use effect::UiGaugeColorCycle;
pub use effect::{ui_update_gauge_fills, LIMIT_FULL_COLORS};
/// Supplies material assets required by [`LifestreamUi`] drawing parameters.
pub use material::UiGaugeMaterial;
pub use material::UiGaugeMaterialPlugin;

use bevy::prelude::*;

/// Registers framed gauge materials and real-time gauge effects.
pub(super) struct UiGaugePlugin;

impl Plugin for UiGaugePlugin {
    /// Registers the gauge material pipeline and runtime color-cycle system.
    fn build(&self, app: &mut App) {
        app.add_plugins(material::UiGaugeMaterialPlugin)
            .add_systems(
                Update,
                (effect::ui_update_gauge_color_cycles, ui_update_gauge_fills)
                    .run_if(in_state(AppState::Running)),
            );
    }
}

/// Retains caller-owned gauge values until its framed quad retires.
///
/// Menu presentation produces this component. [`ui_update_gauge_fills`] consumes
/// changed values before rendering; the material owns source-space conversion.
#[derive(Component)]
pub struct UiGaugeFill {
    /// Caller-owned horizontal fill extent in logical UI pixels, clamped to the frame.
    pub width: f32,
    /// Caller-owned fill color in packed display-space ARGB byte units.
    pub argb: u32,
}

/// Selects the color treatment for a horizontal menu gauge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiGaugeStyle {
    /// Draws the next-level experience gauge.
    Experience,
    /// Draws a normal Limit gauge.
    LimitNormal,
    /// Draws the blue Limit gauge used while Sadness is active.
    LimitSadness,
    /// Draws the red Limit gauge used while Fury is active.
    LimitFury,
    /// Draws a full Limit gauge with its eight-color flashing cycle.
    LimitFull,
}

impl UiGaugeStyle {
    /// Returns the `0xAARRGGBB` fill color for this palette state.
    fn argb(&self) -> u32 {
        match self {
            Self::Experience => 0x90802020,
            Self::LimitNormal => 0x90802050,
            Self::LimitSadness => 0x90000080,
            Self::LimitFury => 0x90800000,
            Self::LimitFull => 0x90000080,
        }
    }

    /// Returns the normalized display-space RGBA channels for this palette state.
    fn color(&self) -> Vec4 {
        Vec4::from_array(argb_channels(self.argb()))
    }

    /// Returns the fill inset from the atlas frame's left edge in logical UI pixels.
    fn fill_inset(&self) -> f32 {
        match self {
            Self::Experience => 1.0,
            Self::LimitNormal | Self::LimitSadness | Self::LimitFury | Self::LimitFull => 2.0,
        }
    }
}

/// Selects the color treatment for a character HP or MP underbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiStatUnderbarStyle {
    /// Draws the blue HP underbar.
    Hp,
    /// Draws the green MP underbar.
    Mp,
}

impl UiStatUnderbarStyle {
    /// Returns the `0xAARRGGBB` fill color for the underbar.
    fn argb(&self) -> u32 {
        match self {
            Self::Hp => 0x800080ff,
            Self::Mp => 0x8000ff80,
        }
    }
}

mod draw;
