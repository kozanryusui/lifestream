//! Supplies atlas sprites for battle result numbers, result labels and target labels.
//!
//! Common UI loading binds the result rectangles to damage and healing palettes.
//! Battle presentation places these sprites in logical UI pixels; source page
//! coordinates and the two-times texture resolution stay inside this loader.

use lifestream_ui::atlas::{UiPaletteSprite, UiResourceAtlas};
use lifestream_ui::resources::palette_sprite::{load_palette_sprite_rect, BattleWindowPage};

use anyhow::{anyhow, Result};
use bevy::prelude::*;

/// Retains palette-bound battle result sprites throughout UI resource ownership.
#[derive(Resource)]
pub struct BattleResultGlyphs {
    /// Damage and miss sprites bound to battle-window palette seven.
    pub damage: ResultGlyphSet,
    /// Healing sprites bound to battle-window palette four.
    pub healing: ResultGlyphSet,
    /// `TARGET` label drawn above targetable enemies, 48 by 16 logical pixels,
    /// bound to battle-window palette seven.
    pub target: UiPaletteSprite,
}

/// Supplies result rectangles in logical UI pixels for a selected palette.
pub struct ResultGlyphSet {
    /// Decimal digit sprites indexed from zero through nine, each eight by eleven logical pixels.
    pub digits: [UiPaletteSprite; 10],
    /// Miss label with a 24 by 11 logical-pixel extent.
    pub miss: UiPaletteSprite,
    /// Death label with a 32 by 10 logical-pixel extent.
    pub death: UiPaletteSprite,
    /// Restoration label halves with 32 by 10 and 18 by 10 logical-pixel extents.
    pub restoration: [UiPaletteSprite; 2],
    /// MP suffix with a 15 by five logical-pixel extent.
    pub mp: UiPaletteSprite,
}

/// Binds result graphics to damage and healing palettes during common UI loading.
pub(super) fn load(atlas: &UiResourceAtlas) -> Result<BattleResultGlyphs> {
    Ok(BattleResultGlyphs {
        damage: load_palette(atlas, 7)?,
        healing: load_palette(atlas, 4)?,
        // Native (0, 0xd0) 48x16 becomes page C (0, 160) 96x32 after doubling
        // source coordinates and subtracting the 256-pixel page origin from Y.
        target: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::C,
            7,
            0,
            160,
            96,
            32,
            48.0,
            16.0,
        )?,
    })
}

/// Maps result rectangles from two-times texture pixels into logical UI sprites.
fn load_palette(atlas: &UiResourceAtlas, palette: usize) -> Result<ResultGlyphSet> {
    // Native (0x98 + 8*d, 0x88) becomes page D (48 + 16*d, 16)
    // after doubling source coordinates and subtracting the 256-pixel page origin.
    let digits: Vec<_> = (0..10)
        .map(|digit| {
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::D,
                palette,
                48 + 16 * digit,
                16,
                16,
                22,
                8.0,
                11.0,
            )
        })
        .collect::<Result<_>>()?;
    Ok(ResultGlyphSet {
        digits: digits
            .try_into()
            .map_err(|_| anyhow!("battle result digit count differs from ten"))?,
        miss: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::D,
            palette,
            0,
            16,
            48,
            22,
            24.0,
            11.0,
        )?,
        death: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::C,
            palette,
            64,
            192,
            64,
            20,
            32.0,
            10.0,
        )?,
        restoration: [
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::C,
                palette,
                64,
                212,
                64,
                20,
                32.0,
                10.0,
            )?,
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::C,
                palette,
                64,
                232,
                36,
                20,
                18.0,
                10.0,
            )?,
        ],
        mp: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::D,
            palette,
            0,
            38,
            30,
            10,
            15.0,
            5.0,
        )?,
    })
}
