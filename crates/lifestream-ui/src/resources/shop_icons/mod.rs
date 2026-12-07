//! Shop icon atlas geometry and source mappings live here.
//!
//! Required GUI loading maps item, materia, level-star, and materia-stat
//! sprites into the indexed UI atlas. Shop rendering consumes typed sprites
//! and palette-row materials without parsing TEX data.

use super::materia::MateriaSpriteSet;
use crate::atlas::{UiPaletteSprite, UiResourceAtlas};

use anyhow::Result;
use lifestream_formats::{ItemId, MateriaCategory};

/// Source size of battle-window shop icons in texture pixels.
const ICON_SIZE: usize = 32;
/// Logical display size after the menu camera downsamples source pixels.
const ICON_DISPLAY_SIZE: f32 = 16.0;
/// Raw materia-stat glyph source size in `btl_win_d_h.tex` pixels.
const MATERIA_STAT_GLYPH_SOURCE_SIZE: usize = 16;
/// Materia-stat glyph display size in logical UI pixels.
const MATERIA_STAT_GLYPH_DISPLAY_SIZE: f32 = 8.0;

/// Stores the twelve icon families selected by a [`ItemId`].
#[derive(Debug)]
struct NormalItemIconSet {
    /// Item IDs `0x000..=0x07F`.
    items: UiPaletteSprite,
    /// Item IDs `0x080..=0x08F`.
    weapons_80_8f: UiPaletteSprite,
    /// Item IDs `0x090..=0x09F`.
    weapons_90_9f: UiPaletteSprite,
    /// Item IDs `0x0A0..=0x0AF`.
    weapons_a0_af: UiPaletteSprite,
    /// Item IDs `0x0B0..=0x0BD`.
    weapons_b0_bd: UiPaletteSprite,
    /// Item IDs `0x0BE..=0x0C8`.
    weapons_be_c8: UiPaletteSprite,
    /// Item IDs `0x0C9..=0x0D6`.
    weapons_c9_d6: UiPaletteSprite,
    /// Item IDs `0x0D7..=0x0E4`.
    weapons_d7_e4: UiPaletteSprite,
    /// Item IDs `0x0E5..=0x0F1`.
    weapons_e5_f1: UiPaletteSprite,
    /// Item IDs `0x0F2..=0x0FF`.
    weapons_f2_ff: UiPaletteSprite,
    /// Armor IDs `0x100..=0x11F`.
    armor: UiPaletteSprite,
    /// Accessory IDs `0x120..=0x13F`.
    accessories: UiPaletteSprite,
}

impl NormalItemIconSet {
    /// Returns the sprite family selected by `item_id`.
    fn get(&self, item_id: &ItemId) -> &UiPaletteSprite {
        match item_id.raw() {
            0x000..=0x07F => &self.items,
            0x080..=0x08F => &self.weapons_80_8f,
            0x090..=0x09F => &self.weapons_90_9f,
            0x0A0..=0x0AF => &self.weapons_a0_af,
            0x0B0..=0x0BD => &self.weapons_b0_bd,
            0x0BE..=0x0C8 => &self.weapons_be_c8,
            0x0C9..=0x0D6 => &self.weapons_c9_d6,
            0x0D7..=0x0E4 => &self.weapons_d7_e4,
            0x0E5..=0x0F1 => &self.weapons_e5_f1,
            0x0F2..=0x0FF => &self.weapons_f2_ff,
            0x100..=0x11F => &self.armor,
            0x120.. => &self.accessories,
        }
    }
}

/// Shop atlas sprites stored inside [`super::GuiResources`].
#[derive(Debug)]
pub struct ShopIconResource {
    /// Twelve normal-item family icons in renderer icon-index order.
    normal_items: NormalItemIconSet,
    /// Filled level star for every materia category.
    filled_stars: MateriaSpriteSet,
    /// Unfilled level star for every materia category.
    unfilled_stars: MateriaSpriteSet,
    /// White plus glyph used before positive materia equipment effects.
    positive_stat_sign: UiPaletteSprite,
    /// White minus glyph used before negative materia equipment effects.
    negative_stat_sign: UiPaletteSprite,
    /// White percent glyph appended to materia HP and MP effects.
    stat_percent: UiPaletteSprite,
}

impl ShopIconResource {
    /// Returns the icon selected by a unified normal-item identifier.
    pub fn item(&self, item_id: &ItemId) -> &UiPaletteSprite {
        self.normal_items.get(item_id)
    }

    /// Returns a filled level star for a semantic materia category.
    pub fn filled_star(&self, category: &MateriaCategory) -> &UiPaletteSprite {
        self.filled_stars.get(category)
    }

    /// Returns an unfilled level star for a semantic materia category.
    pub fn unfilled_star(&self, category: &MateriaCategory) -> &UiPaletteSprite {
        self.unfilled_stars.get(category)
    }

    /// Returns the white plus glyph for a positive materia equipment effect.
    pub fn positive_stat_sign(&self) -> &UiPaletteSprite {
        &self.positive_stat_sign
    }

    /// Returns the white minus glyph for a negative materia equipment effect.
    pub fn negative_stat_sign(&self) -> &UiPaletteSprite {
        &self.negative_stat_sign
    }

    /// Returns the white percent glyph for a materia HP or MP effect.
    pub fn stat_percent(&self) -> &UiPaletteSprite {
        &self.stat_percent
    }
}

mod loader;

pub(in crate::resources) use loader::load_shop_icons;
