//! Shop icon atlas loading lives here.

use super::*;
use crate::resources::materia::load_materia_sprite_set;
use crate::resources::palette_sprite::{load_palette_sprite, BattleWindowPage};

/// Loads indexed shop sprites from battle-window pages in the UI atlas.
pub(in crate::resources) fn load_shop_icons(atlas: &UiResourceAtlas) -> Result<ShopIconResource> {
    let normal_items = NormalItemIconSet {
        items: load_palette_sprite(
            atlas,
            BattleWindowPage::A,
            1,
            192,
            224,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_80_8f: load_palette_sprite(
            atlas,
            BattleWindowPage::A,
            1,
            224,
            224,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_90_9f: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            224,
            0,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_a0_af: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            192,
            0,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_b0_bd: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            224,
            32,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_be_c8: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            192,
            32,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_c9_d6: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            224,
            96,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_d7_e4: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            192,
            64,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_e5_f1: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            224,
            64,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        weapons_f2_ff: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            192,
            96,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        armor: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            192,
            128,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
        accessories: load_palette_sprite(
            atlas,
            BattleWindowPage::C,
            1,
            224,
            128,
            ICON_SIZE,
            ICON_DISPLAY_SIZE,
        )?,
    };
    let filled_stars = load_materia_sprite_set(atlas, 32, 64)?;
    let unfilled_stars = load_materia_sprite_set(atlas, 32, 96)?;
    let positive_stat_sign = load_palette_sprite(
        atlas,
        BattleWindowPage::D,
        7,
        48,
        176,
        MATERIA_STAT_GLYPH_SOURCE_SIZE,
        MATERIA_STAT_GLYPH_DISPLAY_SIZE,
    )?;
    let negative_stat_sign = load_palette_sprite(
        atlas,
        BattleWindowPage::D,
        7,
        16,
        224,
        MATERIA_STAT_GLYPH_SOURCE_SIZE,
        MATERIA_STAT_GLYPH_DISPLAY_SIZE,
    )?;
    let stat_percent = load_palette_sprite(
        atlas,
        BattleWindowPage::D,
        7,
        48,
        208,
        MATERIA_STAT_GLYPH_SOURCE_SIZE,
        MATERIA_STAT_GLYPH_DISPLAY_SIZE,
    )?;
    Ok(ShopIconResource {
        normal_items,
        filled_stars,
        unfilled_stars,
        positive_stat_sign,
        negative_stat_sign,
        stat_percent,
    })
}
