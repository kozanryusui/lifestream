//! Defines navigation actor markers with their color and blink timing.
//!
//! Each marker contains its model selection and display parameters. The
//! renderer projects these definitions without reconstructing a numeric slot.

use crate::model::WorldModel;
use bevy::prelude::{Color, Rect};

/// Base marker frame in source atlas pixels.
pub(super) const BASE_FRAME: Rect = Rect::new(4.0, 4.0, 12.0, 12.0);
/// Alternate compact-map marker frame in source atlas pixels.
pub(super) const COMPACT_ALTERNATE_FRAME: Rect = Rect::new(4.0, 20.0, 12.0, 28.0);
/// Alternate expanded-map marker frame in source atlas pixels.
pub(super) const EXPANDED_ALTERNATE_FRAME: Rect = Rect::new(4.0, 36.0, 12.0, 44.0);

/// Selects the controlled actor or a world model for a map marker.
pub(super) enum MarkerTarget {
    /// Current player-controlled actor.
    Controlled,
    /// First visible actor with the requested model identity.
    Model(WorldModel),
}

/// Describes a navigation actor marker across fixed and render phases.
pub(super) struct MarkerDefinition {
    /// Actor selected from the scene's logical world population.
    pub target: MarkerTarget,
    /// Sprite tint in sRGB display channels with alpha.
    pub color: Color,
    /// Phase offset in 30 Hz fixed ticks for the marker's alternate frame.
    pub blink_offset_ticks: u32,
    /// Number of 30 Hz fixed ticks spent on each marker frame; always positive.
    pub blink_half_period_ticks: u32,
}

/// Navigation markers in their native drawing order.
pub(super) const MARKERS: [MarkerDefinition; 6] = [
    MarkerDefinition {
        target: MarkerTarget::Controlled,
        color: Color::srgba_u8(0, 0, 128, 128),
        blink_offset_ticks: 0,
        blink_half_period_ticks: 16,
    },
    MarkerDefinition {
        target: MarkerTarget::Model(WorldModel::Buggy),
        color: Color::srgba_u8(0, 96, 0, 128),
        blink_offset_ticks: 4,
        blink_half_period_ticks: 32,
    },
    MarkerDefinition {
        target: MarkerTarget::Model(WorldModel::TinyBronco),
        color: Color::srgba_u8(96, 96, 0, 128),
        blink_offset_ticks: 8,
        blink_half_period_ticks: 32,
    },
    MarkerDefinition {
        target: MarkerTarget::Model(WorldModel::Highwind),
        color: Color::srgba_u8(96, 96, 96, 128),
        blink_offset_ticks: 12,
        blink_half_period_ticks: 32,
    },
    MarkerDefinition {
        target: MarkerTarget::Model(WorldModel::Submarine),
        color: Color::srgba_u8(96, 0, 96, 128),
        blink_offset_ticks: 16,
        blink_half_period_ticks: 32,
    },
    MarkerDefinition {
        target: MarkerTarget::Model(WorldModel::RiddenChocobo),
        color: Color::srgba_u8(0, 96, 96, 128),
        blink_offset_ticks: 20,
        blink_half_period_ticks: 32,
    },
];
