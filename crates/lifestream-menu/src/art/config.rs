//! Config sound icons map the battle-window atlas to logical UI sprites.

use anyhow::Result;
use lifestream_ui::atlas::{UiPaletteSprite, UiResourceAtlas};
use lifestream_ui::resources::palette_sprite::{load_palette_sprite, BattleWindowPage};

/// Loads music and effect icons at sixteen logical pixels per side.
pub(super) fn load(atlas: &UiResourceAtlas) -> Result<[UiPaletteSprite; 2]> {
    // Virtual positions (0x32,0x40) and (0x42,0x40) double into page A.
    Ok([
        load_palette_sprite(atlas, BattleWindowPage::A, 11, 100, 128, 32, 16.0)?,
        load_palette_sprite(atlas, BattleWindowPage::A, 11, 132, 128, 32, 16.0)?,
    ])
}
