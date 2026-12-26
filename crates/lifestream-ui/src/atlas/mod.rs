//! Shared indexed atlas for UI resources.
//!
//! This module owns the GPU resources used by text, clock glyphs, cursors, and
//! shop sprites. Palette-row [`UiGlyphMaterial`] assets hold the atlas image
//! and palette image handles used for drawing. Resource-specific modules
//! consume geometry metadata and request material handles from
//! [`UiResourceAtlas`].

mod material;
mod sprite;

pub use material::{UiGlyphMaterial, UiGlyphMaterialPlugin};
pub use sprite::{UiAtlasSprite, UiAtlasUv, UiPaletteSprite};

use crate::{
    clock::CLOCK_PALETTE_INDEX,
    resources::{
        FieldHelperPalette, FontColor, CURSOR_HAND_PALETTE_INDEX, CURSOR_REFUSED_PALETTE_INDEX,
        CURSOR_SHADOW_ALPHA, CURSOR_SHADOW_PALETTE_INDEX, REFUSAL_CROSS_COLORS,
    },
};
use lifestream_app::vfs::VFS;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::{common::image::Color as FormatColor, TEX};
use log::{info, warn};

/// VFS path for the left hi-res font atlas half.
const SPLIT_A_PATH: &str = "ff7/data/menu/usfont_a_h.tex";

/// VFS path for the right hi-res font atlas half.
const SPLIT_B_PATH: &str = "ff7/data/menu/usfont_b_h.tex";

/// VFS path for the battle-window atlas half that contains the cursor shadow.
const BTL_WIN_A_H_PATH: &str = "ff7/data/menu/btl_win_a_h.tex";

/// VFS path for the battle-window atlas half that contains clock glyphs and the hand cursor.
const BTL_WIN_B_H_PATH: &str = "ff7/data/menu/btl_win_b_h.tex";

/// VFS path for the third high-resolution battle-window atlas page.
const BTL_WIN_C_H_PATH: &str = "ff7/data/menu/btl_win_c_h.tex";

/// VFS path for the fourth high-resolution battle-window atlas page.
const BTL_WIN_D_H_PATH: &str = "ff7/data/menu/btl_win_d_h.tex";

/// VFS path for the high-resolution field helper atlas.
const FIELD_HELPER_PATH: &str = "ff7/data/field/hand_1.tex";

/// Width of the UI glyph palette texture in palette indices.
const UI_GLYPH_PALETTE_TEXTURE_WIDTH: u32 = 256;

/// Bytes per RGBA palette color in the UI glyph palette texture.
const UI_GLYPH_PALETTE_BYTES_PER_COLOR: usize = 4;

/// Shared atlas geometry metadata and palette-row materials for UI glyph drawing.
#[derive(Resource)]
pub struct UiResourceAtlas {
    /// Indexed atlas image shared by UI sprite materials.
    pub(crate) atlas_texture: Handle<Image>,
    /// Palette image shared by UI sprite materials.
    pub(crate) palette_texture: Handle<Image>,
    /// Material handles indexed by palette row.
    materials_by_palette_row: Vec<Handle<UiGlyphMaterial>>,
    /// Atlas width in texture pixels.
    width: u32,
    /// Atlas height in texture pixels.
    height: u32,
    /// Top Y coordinate of the appended battle-window band in texture pixels.
    battle_window_y_offset: usize,
    /// Left X coordinate of the `btl_win_a_h.tex` half in texture pixels.
    btl_win_a_x_offset: usize,
    /// Top Y coordinate of the `btl_win_c_h.tex` and `btl_win_d_h.tex` row.
    battle_window_second_row_y_offset: usize,
    /// Top Y coordinate of the field-helper band in texture pixels.
    field_helper_y_offset: usize,
    /// Number of palette rows copied from `usfont_a_h.tex`.
    font_palette_count: usize,
    /// Number of palette rows copied from the battle-window palette authority.
    battle_window_palette_count: usize,
    /// Number of palette rows copied from `hand_1.tex`.
    field_helper_palette_count: usize,
    /// Palette row containing the cursor shadow colors with alpha `0x80`.
    cursor_shadow_palette_row: usize,
    /// Palette row that shows only the red cross of the refused hand.
    refusal_cross_palette_row: usize,
}

mod layout;
mod loader;
mod palette;
mod stitch;

use layout::UiAtlasLayout;
pub(crate) use loader::load_resource_atlas;
use palette::{build_palette_texture_pixels, create_palette_materials, upload_image};
use stitch::stitch_unified_indices;

impl UiResourceAtlas {
    /// Returns the atlas width in texture pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Returns the atlas height in texture pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Returns the top Y coordinate of the battle-window source band in texture pixels.
    pub(crate) fn battle_window_y_offset(&self) -> usize {
        self.battle_window_y_offset
    }

    /// Returns the left X coordinate of the `btl_win_a_h.tex` source half in texture pixels.
    pub fn btl_win_a_x_offset(&self) -> usize {
        self.btl_win_a_x_offset
    }

    /// Returns the top Y coordinate of the `btl_win_c_h.tex` and `btl_win_d_h.tex` row.
    pub fn battle_window_second_row_y_offset(&self) -> usize {
        self.battle_window_second_row_y_offset
    }

    /// Returns the top Y coordinate of the field-helper source band in texture pixels.
    pub(crate) fn field_helper_y_offset(&self) -> usize {
        self.field_helper_y_offset
    }

    /// Returns the material handle for a palette row.
    pub(crate) fn material_for_palette_row(
        &self,
        palette_row: usize,
    ) -> Option<&Handle<UiGlyphMaterial>> {
        self.materials_by_palette_row.get(palette_row)
    }

    /// Returns the material handle for a text color.
    pub fn material_for_font_color(&self, color: &FontColor) -> Option<&Handle<UiGlyphMaterial>> {
        self.material_for_palette_row(color.palette_index())
    }

    /// Creates a material for a validated font color.
    pub(crate) fn font_material(&self, color: &FontColor) -> UiGlyphMaterial {
        UiGlyphMaterial::new(
            self.atlas_texture.clone(),
            self.palette_texture.clone(),
            color.palette_index(),
        )
    }

    /// Returns the material handle for a battle-window palette index.
    pub fn material_for_battle_window_palette(
        &self,
        palette_index: usize,
    ) -> Option<&Handle<UiGlyphMaterial>> {
        if palette_index >= self.battle_window_palette_count {
            return None;
        }
        let palette_row = self.font_palette_count.checked_add(palette_index)?;
        self.material_for_palette_row(palette_row)
    }

    /// Returns the palette-texture row for a battle-window palette index.
    pub(crate) fn battle_window_palette_row(&self, palette_index: usize) -> Option<usize> {
        if palette_index >= self.battle_window_palette_count {
            return None;
        }
        self.font_palette_count.checked_add(palette_index)
    }

    /// Returns the material handle for a field-helper palette index.
    pub(crate) fn material_for_field_helper_palette(
        &self,
        palette: FieldHelperPalette,
    ) -> Option<&Handle<UiGlyphMaterial>> {
        if palette.index() >= self.field_helper_palette_count {
            return None;
        }
        let palette_row = self
            .font_palette_count
            .checked_add(self.battle_window_palette_count)?
            .checked_add(palette.index())?;
        self.material_for_palette_row(palette_row)
    }

    /// Returns the material handle for the cursor shadow sprite.
    pub(crate) fn cursor_shadow_material(&self) -> Option<&Handle<UiGlyphMaterial>> {
        self.material_for_palette_row(self.cursor_shadow_palette_row)
    }

    /// Returns the material handle for the red cross without the refused hand.
    pub(crate) fn refusal_cross_material(&self) -> Option<&Handle<UiGlyphMaterial>> {
        self.material_for_palette_row(self.refusal_cross_palette_row)
    }
}
