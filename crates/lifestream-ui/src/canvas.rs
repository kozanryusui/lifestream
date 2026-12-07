//! Top-left UI canvases live here.
//!
//! [`UiCanvas`] owns a render layer and a logical height. Callers use it for
//! UI content that is not attached to a chrome-bearing window, such as boot
//! menu labels or field debug overlays. Canvases draw in the
//! [`UiArtSet::High`] context unless their owner selects another context with
//! [`UiCanvas::with_art`].

use super::{
    draw::screen_top_left_position,
    draw::UiDrawTarget,
    geometry::{LogicalUiPoint, UiPointCoordinates},
    resources::{UiArtSet, CURSOR_HAND_HEIGHT, CURSOR_HAND_WIDTH},
};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

/// Drawable top-left coordinate space outside a UI window.
#[derive(Debug, Clone)]
pub struct UiCanvas {
    /// Render layer used by entities spawned into this canvas.
    layer: RenderLayers,
    /// Height in logical UI pixels used for top-left to bottom-left conversion.
    height: f32,
    /// Optional parent entity for content spawned into this canvas.
    parent: Option<Entity>,
    /// Texture-set context of content spawned into this canvas.
    art: UiArtSet,
}

impl UiCanvas {
    /// Creates a canvas for the given render layer and logical height.
    pub fn new(layer: RenderLayers, height: f32) -> Self {
        Self {
            layer,
            height,
            parent: None,
            art: UiArtSet::High,
        }
    }

    /// Creates a canvas that parents spawned content under `parent`.
    pub fn new_child(layer: RenderLayers, height: f32, parent: Entity) -> Self {
        Self {
            layer,
            height,
            parent: Some(parent),
            art: UiArtSet::High,
        }
    }

    /// Returns this canvas with content drawn in the `art` context.
    pub fn with_art(self, art: UiArtSet) -> Self {
        Self { art, ..self }
    }

    /// Returns the hand cursor center position for a top-left canvas point.
    pub fn cursor_hand_position<Point>(&self, point: Point, z: f32) -> Vec3
    where
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        screen_top_left_position(
            point.x + CURSOR_HAND_WIDTH / 2.0,
            point.y + CURSOR_HAND_HEIGHT / 2.0,
            self.height,
            z,
        )
    }
}

impl UiDrawTarget for UiCanvas {
    /// Returns the canvas render layer.
    fn render_layers(&self) -> &RenderLayers {
        &self.layer
    }

    /// Converts a top-left canvas point into the canvas transform space.
    fn top_left_position(&self, point: LogicalUiPoint, z: f32) -> Vec3 {
        screen_top_left_position(point.x, point.y, self.height, z)
    }

    /// Returns the optional parent that owns canvas content.
    fn parent_entity(&self) -> Option<Entity> {
        self.parent
    }

    /// Returns the canvas texture-set context.
    fn art_set(&self) -> &UiArtSet {
        &self.art
    }
}
