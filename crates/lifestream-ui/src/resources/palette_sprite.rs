//! Battle-window palette sprite construction lives here.
//!
//! Resource-family loaders use this module to map source rectangles from the
//! four high-resolution battle-window texture pages into the unified indexed
//! UI atlas. Runtime menu code receives semantic resources and never sees page
//! identifiers or source coordinates.

use crate::atlas::{UiAtlasSprite, UiAtlasUv, UiPaletteSprite, UiResourceAtlas};

use anyhow::{anyhow, Result};

/// Identifies a high-resolution battle-window texture page during UI loading.
#[derive(Debug, Clone, Copy)]
pub enum BattleWindowPage {
    /// Page A occupies the right half of the first battle-window atlas row.
    A,
    /// Page B occupies the left half of the first battle-window atlas row.
    B,
    /// Page C occupies the left half of the second battle-window atlas row.
    C,
    /// Page D occupies the right half of the second battle-window atlas row.
    D,
}

impl BattleWindowPage {
    /// Returns the page origin in indexed atlas texture pixels.
    fn atlas_origin(&self, atlas: &UiResourceAtlas) -> (usize, usize) {
        match self {
            Self::A => (atlas.btl_win_a_x_offset(), atlas.battle_window_y_offset()),
            Self::B => (0, atlas.battle_window_y_offset()),
            Self::C => (0, atlas.battle_window_second_row_y_offset()),
            Self::D => (
                atlas.btl_win_a_x_offset(),
                atlas.battle_window_second_row_y_offset(),
            ),
        }
    }
}

/// Maps a square battle-window sprite to inset atlas UVs and a palette material.
pub fn load_palette_sprite(
    atlas: &UiResourceAtlas,
    page: BattleWindowPage,
    palette: usize,
    x: usize,
    y: usize,
    source_size: usize,
    display_size: f32,
) -> Result<UiPaletteSprite> {
    load_palette_sprite_rect(
        atlas,
        page,
        palette,
        x,
        y,
        source_size,
        source_size,
        display_size,
        display_size,
    )
}

/// Maps a rectangular battle-window sprite to inset atlas UVs and a palette material.
pub fn load_palette_sprite_rect(
    atlas: &UiResourceAtlas,
    page: BattleWindowPage,
    palette: usize,
    x: usize,
    y: usize,
    source_width: usize,
    source_height: usize,
    display_width: f32,
    display_height: f32,
) -> Result<UiPaletteSprite> {
    let material = atlas
        .material_for_battle_window_palette(palette)
        .ok_or_else(|| anyhow!("battle-window palette {palette} is missing"))?
        .clone();
    let inset_width = source_width
        .checked_sub(1)
        .ok_or_else(|| anyhow!("battle-window sprite source width must be positive"))?;
    let inset_height = source_height
        .checked_sub(1)
        .ok_or_else(|| anyhow!("battle-window sprite source height must be positive"))?;
    let (page_x, page_y) = page.atlas_origin(atlas);
    let atlas_x = page_x
        .checked_add(x)
        .ok_or_else(|| anyhow!("battle-window sprite atlas X coordinate overflows"))?;
    let atlas_y = page_y
        .checked_add(y)
        .ok_or_else(|| anyhow!("battle-window sprite atlas Y coordinate overflows"))?;
    Ok(UiPaletteSprite {
        sprite: UiAtlasSprite {
            uv: UiAtlasUv::from_rect(
                atlas_x as f32 + 0.5,
                atlas_y as f32 + 0.5,
                inset_width as f32,
                inset_height as f32,
                atlas.width() as f32,
                atlas.height() as f32,
            ),
            width: display_width,
            height: display_height,
        },
        material,
    })
}
