//! UI draw target abstraction lives here.
//!
//! [`UiDrawTarget`] describes coordinate spaces that [`LifestreamUi`] can draw into.
//! Window surfaces provide a parent content root. Canvases leave spawned entities
//! unparented so callers can keep them as roots or attach them later.

mod clip;
mod primitives;

pub use primitives::screen_top_left_position;
pub(crate) use primitives::{
    spawn_cursor_with_child_shadow, spawn_solid_rect, window_cursor_position,
    window_top_left_position,
};

use crate::{
    atlas::{UiAtlasUv, UiPaletteSprite},
    geometry::{
        LogicalUiPoint, UiPointCoordinates, UiPointHighRes, UiRectHighRes, UiSizeDimensions,
    },
    handles::{UiClippedTextStyle, UiColorRectHandle, UiCursorHandle, UiTextHandle},
    resources::{FontColor, UiArtSet, UiPortraitSize, CURSOR_HAND_HEIGHT, CURSOR_HAND_WIDTH},
    text::{
        mutable::{UiGlyphStrip, UiTextRun},
        spawn_ui_characters_with_material, spawn_ui_text, TextKerning, UiTextStyle,
    },
    LifestreamUi, UiPointLowRes,
};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Character, Field as FieldText, Text, TextType},
    CharacterId,
};
use log::warn;

/// Describes a top-left UI coordinate space that [`LifestreamUi`] can draw into.
pub trait UiDrawTarget {
    /// Returns the render layer assigned to entities spawned for this target.
    fn render_layers(&self) -> &RenderLayers;

    /// Converts a top-left target point into the target's transform space.
    fn top_left_position(&self, point: LogicalUiPoint, z: f32) -> Vec3;

    /// Returns the entity that owns spawned content, or [`None`] for root content.
    fn parent_entity(&self) -> Option<Entity>;

    /// Returns the texture-set context that selects text widths, digit advance and stretched art.
    fn art_set(&self) -> &UiArtSet;

    /// Returns the hand cursor center position for a top-left target point.
    fn cursor_hand_position(&self, point: LogicalUiPoint, z: f32) -> Vec3 {
        self.top_left_position(
            LogicalUiPoint {
                x: point.x + CURSOR_HAND_WIDTH / 2.0,
                y: point.y + CURSOR_HAND_HEIGHT / 2.0,
            },
            z,
        )
    }
}

mod clipped_text;
mod cursor;
mod mutable;
mod shapes;
mod sprites;
mod text;
