//! Dialog window border resources.
//!
//! This module builds the 9-slice dialog border sprites and spawns border
//! children for dialog windows. Source texture coordinates are menu atlas
//! pixels. Spawned border quads use logical UI pixels in the 320x240 UI
//! coordinate space.

use crate::color::UiColorMaterial;
use crate::resources::sprite::{build_textured_quad, create_sprite_material, extract_subrect};
use crate::window::{UiWindowBorderPiece, UiWindowLayer};

use anyhow::anyhow;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::ui::BorderPiece;
use lifestream_formats::TEX;
use log::info;

/// Per-piece material handle and logical UI pixel size.
#[derive(Debug, Clone)]
struct BorderPieceData {
    /// Sprite material decoded from the border atlas.
    material: Handle<UiColorMaterial>,
    /// Display width in logical UI pixels.
    width: f32,
    /// Display height in logical UI pixels.
    height: f32,
}

/// Resource holding dialog border piece textures.
///
/// Accessors use [`BorderPiece`] so callers do not depend on the storage
/// layout. [`super::GuiResources`] owns this value after loading.
#[derive(Resource, Debug)]
pub struct WindowBinResource {
    /// Top edge sprite.
    top_edge: BorderPieceData,
    /// Bottom edge sprite.
    bottom_edge: BorderPieceData,
    /// Left edge sprite.
    left_edge: BorderPieceData,
    /// Right edge sprite.
    right_edge: BorderPieceData,
    /// Top-left corner sprite.
    top_left: BorderPieceData,
    /// Top-right corner sprite.
    top_right: BorderPieceData,
    /// Bottom-left corner sprite.
    bottom_left: BorderPieceData,
    /// Bottom-right corner sprite.
    bottom_right: BorderPieceData,
}

impl WindowBinResource {
    /// Returns the material handle for `piece`.
    fn material(&self, piece: &BorderPiece) -> &Handle<UiColorMaterial> {
        &self.get(piece).material
    }

    /// Returns the logical UI pixel size for `piece`.
    pub(crate) fn size(&self, piece: &BorderPiece) -> (f32, f32) {
        let d = self.get(piece);
        (d.width, d.height)
    }

    /// Returns the stored data for `piece`.
    fn get(&self, piece: &BorderPiece) -> &BorderPieceData {
        match piece {
            BorderPiece::TopEdge => &self.top_edge,
            BorderPiece::BottomEdge => &self.bottom_edge,
            BorderPiece::LeftEdge => &self.left_edge,
            BorderPiece::RightEdge => &self.right_edge,
            BorderPiece::TopLeft => &self.top_left,
            BorderPiece::TopRight => &self.top_right,
            BorderPiece::BottomLeft => &self.bottom_left,
            BorderPiece::BottomRight => &self.bottom_right,
        }
    }
}

mod loader;
mod spawn;

pub(in crate::resources) use loader::load_borders;
pub(crate) use spawn::spawn_border_pieces;
