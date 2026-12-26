//! Common UI resource loading.
//!
//! This module coordinates resource loaders for dialog borders, cursors, and
//! menu glyph source textures. [`GuiResources`] is the Bevy-facing resource
//! consumed by UI, menu, and debug systems after loading completes. Each
//! resource family lives in its own file so atlas-specific source rectangles
//! and palette choices stay local to that resource.

mod art_set;
mod borders;
mod buttons;
mod cursor;
mod field_helpers;
mod font;
mod font_color;
pub(crate) mod japanese_font;
mod materia;
pub mod palette_sprite;
mod portrait;
mod sheet;
mod shop_icons;
mod sprite;

pub use crate::clock::ClockResource;
use crate::color::UiColorMaterial;
pub use art_set::LOW_DIGIT_STRETCH;
pub(crate) use art_set::LOW_HAND_STRETCH;
pub use art_set::{UiArtSet, UiArtVariants};
pub(crate) use borders::spawn_border_pieces;
pub use borders::WindowBinResource;
pub(crate) use buttons::sync_button_images;
pub use cursor::{CursorResource, CURSOR_HAND_HEIGHT, CURSOR_REFUSED_HEIGHT};
pub(crate) use cursor::{
    CURSOR_HAND_PALETTE_INDEX, CURSOR_HAND_WIDTH, CURSOR_REFUSED_PALETTE_INDEX,
    CURSOR_SHADOW_ALPHA, CURSOR_SHADOW_HEIGHT, CURSOR_SHADOW_PALETTE_INDEX, REFUSAL_CROSS_COLORS,
};
pub use field_helpers::{
    FieldHelperPalette, FieldHelperResource, FIELD_HELPER_HEIGHT, FIELD_HELPER_WIDTH,
};
pub use font::{GlyphMetrics, NumberColor, NumberResource, TextFont};
pub(crate) use font::{MULTIPLICATION_MARK_DISPLAY_SIZE, NUMBER_DIGIT_HEIGHT, NUMBER_DIGIT_WIDTH};
pub use font_color::FontColor;
pub use materia::MateriaUiResource;
pub use portrait::{PortraitResource, UiPortraitSize};
pub use shop_icons::ShopIconResource;
pub(crate) use sprite::build_textured_quad;

use crate::{
    atlas::{UiGlyphMaterial, UiResourceAtlas},
    clock,
};
use lifestream_app::vfs::VFS;

use bevy::prelude::*;
use lifestream_formats::TEX;
use lifestream_vfs::Language;
use log::info;

/// VFS path for `btl_win_a_h.tex`.
const BTL_WIN_A_H_PATH: &str = "ff7/data/menu/btl_win_a_h.tex";
/// VFS path for `btl_win_b_h.tex`.
const BTL_WIN_B_H_PATH: &str = "ff7/data/menu/btl_win_b_h.tex";
/// VFS path for `btl_win_c_h.tex`.
const BTL_WIN_C_H_PATH: &str = "ff7/data/menu/btl_win_c_h.tex";
/// VFS path for `btl_win_d_h.tex`.
const BTL_WIN_D_H_PATH: &str = "ff7/data/menu/btl_win_d_h.tex";

/// Hi-res `btl_win` menu textures used during common UI loading.
struct BattleWindowTextures {
    /// `btl_win_a_h.tex` texture.
    a_h: TEX,
    /// `btl_win_b_h.tex` texture.
    b_h: TEX,
    /// `btl_win_c_h.tex` texture.
    c_h: TEX,
    /// `btl_win_d_h.tex` texture.
    d_h: TEX,
}

/// Shared GUI assets loaded from menu data.
///
/// Produced by [`crate::UiPlugin`] during
/// [`lifestream_app::state::AppState::LoadRequiredResources`].
#[derive(Resource)]
pub struct GuiResources {
    /// Glyph advance metrics decoded from `window.bin`.
    ///
    /// Values use logical UI pixels after the font module applies its width
    /// scale. Each vector index is the printable font-table glyph index.
    pub(crate) glyph_metrics: Vec<GlyphMetrics>,
    /// Indexed atlas texture, palette texture, and palette-row material handles.
    pub atlas: UiResourceAtlas,
    /// Hand cursor and shadow metadata in logical UI pixels.
    pub cursor: CursorResource,
    /// Clock digit and colon metadata in logical UI pixels.
    pub clock: ClockResource,
    /// Field helper hand and arrow metadata in logical UI pixels.
    pub field_helpers: FieldHelperResource,
    /// Fixed-width menu number digit metadata and palette materials.
    pub numbers: NumberResource,
    /// Dialog border materials and sizes in logical UI pixels.
    pub(crate) window_bin: WindowBinResource,
    /// Character portrait image handles for menu screens.
    pub portraits: PortraitResource,
    /// Category-colored materia orbs and Materia status decorations.
    pub materia: materia::MateriaUiResource,
    /// Shop item, star, and materia-stat atlas sprites.
    pub shop_icons: ShopIconResource,
    /// Button images for the button codes of field text.
    pub(crate) buttons: buttons::ButtonImages,
    /// Font of the active language, which text without its own font uses.
    pub font: TextFont,
    /// Japanese font sheets once Japanese was selected.
    ///
    /// They stay loaded after a change to another language, because a loaded field
    /// keeps drawing its dialogs in the font of its language.
    pub(crate) japanese: Option<japanese_font::JapaneseFont>,
}

/// Loads shared GUI resources from the VFS.
///
/// Runs on [`lifestream_app::state::AppState::LoadRequiredResources`]. The loader keeps
/// file-family parsing in focused modules but inserts [`GuiResources`] for
/// later systems.
pub fn ui_load_gui_resources(
    mut commands: Commands,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut glyph_materials: ResMut<Assets<UiGlyphMaterial>>,
    previous: Option<ResMut<GuiResources>>,
) -> Result {
    let textures = BattleWindowTextures::load(&vfs)?;

    let window_bin = borders::load_borders(&textures.c_h, &mut images, &mut materials)?;

    let atlas = crate::atlas::load_resource_atlas(
        &vfs,
        &textures.a_h,
        &textures.b_h,
        &textures.c_h,
        &textures.d_h,
        &mut images,
        &mut glyph_materials,
    )?;
    let glyph_metrics = font::load_glyph_metrics(&vfs)?;
    let clock = clock::load_clock_from_unified_atlas(&atlas)?;
    let cursor = cursor::load_cursor_from_unified_atlas(&atlas)?;
    let field_helpers = field_helpers::load_field_helpers_from_unified_atlas(&atlas)?;
    let numbers = font::load_numbers_from_unified_atlas(&atlas)?;
    let portraits = portrait::load_portraits(&vfs, &mut images)?;
    let materia = materia::load_materia_ui(&atlas)?;
    let shop_icons = shop_icons::load_shop_icons(&atlas)?;
    let buttons = buttons::ButtonImages::load(&vfs, &mut images, &mut materials)?;
    let (font, needs_japanese) = match vfs.vfs.language {
        Language::Ja => (TextFont::Japanese, true),
        _ => (TextFont::Latin, false),
    };
    let japanese = match previous.and_then(|mut gui| gui.japanese.take()) {
        Some(japanese) => Some(japanese),
        None if needs_japanese => Some(japanese_font::JapaneseFont::load(
            &vfs,
            &mut images,
            &mut materials,
        )?),
        None => None,
    };
    commands.insert_resource(GuiResources {
        glyph_metrics,
        atlas,
        cursor,
        clock,
        field_helpers,
        numbers,
        window_bin,
        portraits,
        materia,
        shop_icons,
        buttons,
        font,
        japanese,
    });
    info!("GUI resources loaded");

    Ok(())
}

impl BattleWindowTextures {
    /// Parses the hi-res `btl_win` textures available in the VFS.
    fn load(vfs: &VFS) -> anyhow::Result<Self> {
        Ok(Self {
            a_h: vfs.get_parsed(BTL_WIN_A_H_PATH)?,
            b_h: vfs.get_parsed(BTL_WIN_B_H_PATH)?,
            c_h: vfs.get_parsed(BTL_WIN_C_H_PATH)?,
            d_h: vfs.get_parsed(BTL_WIN_D_H_PATH)?,
        })
    }
}
