//! Entity-owned UI entity handles live here.
//!
//! Menu renderers store these handles while their screen is active. Handles
//! expose entity ownership and drawing surfaces without querying semantic
//! marker components. They do not own domain state or automatic data binding.

use super::window::UiWindowSurface;
use super::{atlas::UiGlyphMaterial, resources::FontColor};
use crate::color::UiColorMaterial;

use bevy::prelude::*;

/// Owns the root entity of a menu screen hierarchy.
#[derive(Debug, Clone, Copy)]
pub struct UiScreenHandle {
    /// Root entity whose descendants contain every screen window.
    pub root: Entity,
}

/// Owns a chrome-bearing window root and its drawable content surface.
#[derive(Debug, Clone)]
pub struct UiWindowHandle {
    /// Root entity that owns window chrome, animation, and descendants.
    pub root: Entity,
    /// Drawable child surface in logical UI pixels.
    pub surface: UiWindowSurface,
    /// Window root depth in Bevy UI coordinates.
    pub z: f32,
}

/// Owns a bitmap text root and its glyph descendants.
#[derive(Debug, Clone, Copy)]
pub struct UiTextHandle {
    /// Root entity whose children contain bitmap glyph quads.
    pub root: Entity,
}

/// Owns a hand cursor and its shadow child.
#[derive(Debug, Clone, Copy)]
pub struct UiCursorHandle {
    /// Hand entity positioned in its target's local coordinate space.
    pub hand: Entity,
    /// Shadow entity parented under [`Self::hand`].
    pub shadow: Entity,
}

/// Owns a solid-color quad and its mutable color material.
#[derive(Debug, Clone)]
pub struct UiColorRectHandle {
    /// Quad entity positioned in its target's local coordinate space.
    pub entity: Entity,
    /// Unique color material owned by [`Self::entity`].
    pub material: Handle<UiColorMaterial>,
}

/// Owns a font color material constrained to a caller-selected clip rectangle.
#[derive(Debug, Clone)]
pub struct UiClippedTextStyle {
    /// Font color used for glyph layout and material selection.
    pub color: FontColor,
    /// Material discarded when the owning screen releases this style.
    pub material: Handle<UiGlyphMaterial>,
    /// Clipped materials of the Japanese font pages; empty for other languages.
    pub(crate) sheet_materials: Vec<Handle<UiColorMaterial>>,
}
