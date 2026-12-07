//! Field helper sprite metadata.
//!
//! This module maps the field helper hand and arrow frames into the unified UI
//! atlas. Source rectangles are high-resolution `hand_1.tex` pixels from the
//! field data directory. Display sizes are logical UI pixels in the `320x240`
//! UI coordinate space.

use crate::atlas::{UiAtlasSprite, UiAtlasUv, UiGlyphMaterial, UiResourceAtlas};

use bevy::prelude::{Handle, Resource};
use lifestream_formats::ui::AtlasRect;
use log::info;

/// Display width of field helper sprites in logical UI pixels.
pub const FIELD_HELPER_WIDTH: f32 = 15.0;
/// Display height of field helper sprites in logical UI pixels.
pub const FIELD_HELPER_HEIGHT: f32 = 15.0;
/// Source width of field helper sprites in `hand_1.tex` pixels.
const FIELD_HELPER_SOURCE_WIDTH: usize = 32;
/// Source height of field helper sprites in `hand_1.tex` pixels.
const FIELD_HELPER_SOURCE_HEIGHT: usize = 32;

/// Palette roles used by field helper sprites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldHelperPalette {
    /// Material code `1`: player hand marker colors.
    Hand,
    /// Material code `9`: red exit and map arrow colors.
    RedArrow,
    /// Material code `4`: green map arrow colors.
    GreenArrow,
}

impl FieldHelperPalette {
    /// Returns every field helper palette required by the renderer.
    pub fn all() -> [Self; 3] {
        [Self::Hand, Self::RedArrow, Self::GreenArrow]
    }

    /// Returns the raw `hand_1.tex` palette row index.
    pub fn index(&self) -> usize {
        match self {
            Self::Hand => 1,
            Self::RedArrow => 9,
            Self::GreenArrow => 4,
        }
    }
}

/// Resource holding field helper atlas metadata.
///
/// The resource is stored in [`super::GuiResources`] after GUI loading
/// completes. Field gameplay systems consume the sprite metadata and material
/// handles without loading TEX data.
#[derive(Resource, Debug)]
pub struct FieldHelperResource {
    /// Palette-row material used by the player hand marker.
    pub hand_material: Handle<UiGlyphMaterial>,
    /// Palette-row material used by red exit and map arrows.
    pub red_arrow_material: Handle<UiGlyphMaterial>,
    /// Palette-row material used by green map arrows.
    pub green_arrow_material: Handle<UiGlyphMaterial>,
    /// Player hand marker sprite metadata in logical UI pixels.
    pub player_hand: UiAtlasSprite,
    /// Arrow animation frames in logical UI pixels.
    pub arrow_frames: [UiAtlasSprite; 4],
}

/// Builds field helper sprite metadata for the unified UI atlas.
pub(super) fn load_field_helpers_from_unified_atlas(
    atlas: &UiResourceAtlas,
) -> anyhow::Result<FieldHelperResource> {
    let hand_material = atlas
        .material_for_field_helper_palette(FieldHelperPalette::Hand)
        .ok_or_else(|| anyhow::anyhow!("field helper hand palette row is missing"))?
        .clone();
    let red_arrow_material = atlas
        .material_for_field_helper_palette(FieldHelperPalette::RedArrow)
        .ok_or_else(|| anyhow::anyhow!("field helper red arrow palette row is missing"))?
        .clone();
    let green_arrow_material = atlas
        .material_for_field_helper_palette(FieldHelperPalette::GreenArrow)
        .ok_or_else(|| anyhow::anyhow!("field helper green arrow palette row is missing"))?
        .clone();
    let arrow_frames = std::array::from_fn(|frame| {
        create_field_helper_sprite(
            offset_rect(&arrow_rect(frame), atlas.field_helper_y_offset()),
            atlas.width() as usize,
            atlas.height() as usize,
        )
    });

    info!("Loaded field helper sprite metadata from unified UI atlas");
    Ok(FieldHelperResource {
        hand_material,
        red_arrow_material,
        green_arrow_material,
        player_hand: create_field_helper_sprite(
            offset_rect(&PLAYER_HAND_RECT, atlas.field_helper_y_offset()),
            atlas.width() as usize,
            atlas.height() as usize,
        ),
        arrow_frames,
    })
}

/// Player hand source rectangle in `hand_1.tex`.
const PLAYER_HAND_RECT: AtlasRect = AtlasRect {
    x: 0,
    y: 0,
    w: FIELD_HELPER_SOURCE_WIDTH,
    h: FIELD_HELPER_SOURCE_HEIGHT,
};

/// Returns the source rectangle for an arrow animation frame.
///
/// `frame` must be less than `4`. Callers pass values from
/// [`std::array::from_fn`] with length `4`.
fn arrow_rect(frame: usize) -> AtlasRect {
    AtlasRect {
        x: FIELD_HELPER_SOURCE_WIDTH * (frame + 1),
        y: 0,
        w: FIELD_HELPER_SOURCE_WIDTH,
        h: FIELD_HELPER_SOURCE_HEIGHT,
    }
}

/// Returns `rect` shifted into the unified atlas coordinate space.
fn offset_rect(rect: &AtlasRect, y_offset: usize) -> AtlasRect {
    AtlasRect {
        x: rect.x,
        y: rect.y.saturating_add(y_offset),
        w: rect.w,
        h: rect.h,
    }
}

/// Creates field helper sprite metadata from atlas coordinates.
///
/// The UVs end at the centers of the edge texels, so filtering at the
/// sprite edges does not sample the neighbouring hand or arrow cells.
fn create_field_helper_sprite(
    rect: AtlasRect,
    atlas_width: usize,
    atlas_height: usize,
) -> UiAtlasSprite {
    UiAtlasSprite {
        uv: UiAtlasUv::from_texel_center_rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            atlas_width,
            atlas_height,
        ),
        width: FIELD_HELPER_WIDTH,
        height: FIELD_HELPER_HEIGHT,
    }
}
