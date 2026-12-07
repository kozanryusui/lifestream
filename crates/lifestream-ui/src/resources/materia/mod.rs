//! Materia sprite resources live here.
//!
//! Required UI loading maps category-colored orbs and Materia status
//! decorations into the indexed atlas. UI widgets and menu screens select orb
//! sprites through [`MateriaCategory`] and status sprites through named APIs.

use super::palette_sprite::{load_palette_sprite, load_palette_sprite_rect, BattleWindowPage};
use crate::atlas::{UiPaletteSprite, UiResourceAtlas};

use anyhow::Result;
use lifestream_formats::MateriaCategory;

/// Source size of category-colored materia sprites in texture pixels.
const MATERIA_SPRITE_SOURCE_SIZE: usize = 32;
/// Display size of category-colored materia sprites in logical UI pixels.
const MATERIA_SPRITE_DISPLAY_SIZE: f32 = 16.0;
/// Source rectangle in `btl_win_a_h.tex` pixels for the Check status MP heading.
const MP_HEADING_SOURCE: (usize, usize, usize, usize) = (0, 32, 80, 32);
/// Logical display size for the Check status MP heading.
const MP_HEADING_DISPLAY_SIZE: (f32, f32) = (40.0, 16.0);

/// Stores a palette-bound sprite for every semantic materia category.
#[derive(Debug)]
pub(super) struct MateriaSpriteSet {
    /// Command materia sprite using battle-window palette `8`.
    command: UiPaletteSprite,
    /// Independent materia sprite using battle-window palette `9`.
    independent: UiPaletteSprite,
    /// Magic materia sprite using battle-window palette `4`.
    magic: UiPaletteSprite,
    /// Summon materia sprite using battle-window palette `10`.
    summon: UiPaletteSprite,
    /// Support materia sprite using battle-window palette `5`.
    support: UiPaletteSprite,
}

impl MateriaSpriteSet {
    /// Returns the sprite selected by `category`.
    pub(super) fn get(&self, category: &MateriaCategory) -> &UiPaletteSprite {
        match category {
            MateriaCategory::Command => &self.command,
            MateriaCategory::Independent => &self.independent,
            MateriaCategory::Magic => &self.magic,
            MateriaCategory::Summon => &self.summon,
            MateriaCategory::Support => &self.support,
        }
    }
}

/// Stores the common materia orb sprites used by UI widgets and menu screens.
#[derive(Debug)]
pub struct MateriaUiResource {
    /// Materia orb sprite for every semantic category.
    orbs: MateriaSpriteSet,
    /// Fixed MP heading used by the Check ability-status panel.
    mp_heading: UiPaletteSprite,
}

impl MateriaUiResource {
    /// Returns the orb sprite selected by `category`.
    pub fn orb(&self, category: &MateriaCategory) -> &UiPaletteSprite {
        self.orbs.get(category)
    }

    /// Returns the fixed MP heading used by the Check ability-status panel.
    pub fn mp_heading(&self) -> &UiPaletteSprite {
        &self.mp_heading
    }
}

/// Loads a category-colored sprite set from a shared atlas source rectangle.
pub(super) fn load_materia_sprite_set(
    atlas: &UiResourceAtlas,
    x: usize,
    y: usize,
) -> Result<MateriaSpriteSet> {
    Ok(MateriaSpriteSet {
        command: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            8,
            x,
            y,
            MATERIA_SPRITE_SOURCE_SIZE,
            MATERIA_SPRITE_DISPLAY_SIZE,
        )?,
        independent: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            9,
            x,
            y,
            MATERIA_SPRITE_SOURCE_SIZE,
            MATERIA_SPRITE_DISPLAY_SIZE,
        )?,
        magic: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            4,
            x,
            y,
            MATERIA_SPRITE_SOURCE_SIZE,
            MATERIA_SPRITE_DISPLAY_SIZE,
        )?,
        summon: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            10,
            x,
            y,
            MATERIA_SPRITE_SOURCE_SIZE,
            MATERIA_SPRITE_DISPLAY_SIZE,
        )?,
        support: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            5,
            x,
            y,
            MATERIA_SPRITE_SOURCE_SIZE,
            MATERIA_SPRITE_DISPLAY_SIZE,
        )?,
    })
}

/// Loads materia orbs and status decorations from the unified indexed UI atlas.
pub(super) fn load_materia_ui(atlas: &UiResourceAtlas) -> Result<MateriaUiResource> {
    let (x, y, width, height) = MP_HEADING_SOURCE;
    let (display_width, display_height) = MP_HEADING_DISPLAY_SIZE;
    Ok(MateriaUiResource {
        orbs: load_materia_sprite_set(atlas, 0, 64)?,
        mp_heading: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::A,
            1,
            x,
            y,
            width,
            height,
            display_width,
            display_height,
        )?,
    })
}
