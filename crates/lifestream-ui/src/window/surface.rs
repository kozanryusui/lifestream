//! UI window drawing surfaces live here.
//!
//! [`UiWindowSurface`] wraps a
//! [`UiWindowContentRoot`](super::UiWindowContentRoot) coordinate
//! space, size, render layer, and texture-set context.

use crate::{
    draw::{window_top_left_position, UiDrawTarget},
    geometry::{LogicalUiPoint, UiRectCoordinates},
    resources::UiArtSet,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Defines drawable geometry and ownership inside a UI window.
///
/// Window spawning produces this component for menu systems that retain
/// content roots. It remains authoritative until its owning window despawns.
#[derive(Component, Debug, Clone)]
pub struct UiWindowSurface {
    /// Child entity where content is parented.
    pub content_root: Entity,
    /// Window width in logical UI pixels.
    pub width: f32,
    /// Window height in logical UI pixels.
    pub height: f32,
    /// Render layer used by entities spawned into this surface.
    layer: RenderLayers,
    /// Texture-set context of content spawned into this surface.
    art: UiArtSet,
}

impl UiWindowSurface {
    /// Creates a window surface for an existing content root.
    pub fn new<Width, Height>(
        content_root: Entity,
        width: Width,
        height: Height,
        layer: RenderLayers,
        art: UiArtSet,
    ) -> Self
    where
        Width: Into<f32>,
        Height: Into<f32>,
    {
        Self {
            content_root,
            width: width.into(),
            height: height.into(),
            layer,
            art,
        }
    }

    /// Returns this surface geometry with `content_root` as its drawing parent.
    pub(crate) fn with_content_root(&self, content_root: Entity) -> Self {
        Self {
            content_root,
            width: self.width,
            height: self.height,
            layer: self.layer.clone(),
            art: self.art,
        }
    }

    /// Returns this surface with drawing dimensions derived from `rect`.
    ///
    /// `Rect` selects the authored coordinate space converted at the UI boundary.
    pub fn with_dimensions<Rect>(&self, rect: &Rect) -> Self
    where
        Rect: UiRectCoordinates,
    {
        let rect = rect.logical_rect();
        Self {
            content_root: self.content_root,
            width: rect.width,
            height: rect.height,
            layer: self.layer.clone(),
            art: self.art,
        }
    }
}

impl UiDrawTarget for UiWindowSurface {
    /// Returns the window surface render layer.
    fn render_layers(&self) -> &RenderLayers {
        &self.layer
    }

    /// Converts a top-left window point into this surface's local transform.
    fn top_left_position(&self, point: LogicalUiPoint, z: f32) -> Vec3 {
        window_top_left_position(point.x, point.y, self.width, self.height, z)
    }

    /// Returns the content root that owns surface content.
    fn parent_entity(&self) -> Option<Entity> {
        Some(self.content_root)
    }

    /// Returns the surface texture-set context.
    fn art_set(&self) -> &UiArtSet {
        &self.art
    }
}
