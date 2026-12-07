//! Fixed-width number resources live here.

use super::*;

/// High-resolution digit source width in `btl_win_b_h.tex` pixels.
const NUMBER_SOURCE_WIDTH: usize = 14;
/// High-resolution digit source height in `btl_win_b_h.tex` pixels.
const NUMBER_SOURCE_HEIGHT: usize = 16;
/// High-resolution item-quantity multiplication-mark X in `btl_win_d_h.tex` pixels.
const MULTIPLICATION_MARK_SOURCE_X: usize = 80;
/// High-resolution item-quantity multiplication-mark Y in `btl_win_d_h.tex` pixels.
const MULTIPLICATION_MARK_SOURCE_Y: usize = 208;
/// High-resolution item-quantity multiplication-mark size in `btl_win_d_h.tex` pixels.
const MULTIPLICATION_MARK_SOURCE_SIZE: usize = 16;
/// Multiplication-mark display size in logical UI pixels.
pub(crate) const MULTIPLICATION_MARK_DISPLAY_SIZE: f32 = 8.0;
/// Digit display width in logical UI pixels.
pub(crate) const NUMBER_DIGIT_WIDTH: f32 = 7.0;
/// Digit display height in logical UI pixels.
pub(crate) const NUMBER_DIGIT_HEIGHT: f32 = 8.0;
/// Battle-window palette of [`NumberColor::Red`].
const NUMBER_LOWER_PALETTE_INDEX: usize = 2;
/// Battle-window palette of [`NumberColor::Yellow`].
const NUMBER_HIGHER_PALETTE_INDEX: usize = 6;
/// Battle-window palette for normal or unchanged values.
const NUMBER_NORMAL_PALETTE_INDEX: usize = 7;
/// Battle-window palette of the play-time colon in its dark half second.
const NUMBER_DARK_PALETTE_INDEX: usize = 0;

/// Semantic color used by fixed-width menu numbers.
#[derive(Debug, Clone, Copy)]
pub enum NumberColor {
    /// Palette 2: a comparison value below the current value, or a value of a character at 0 HP.
    Red,
    /// Palette 6: a comparison value above the current value, or current HP or MP at or below a quarter of its maximum.
    Yellow,
    /// Palette 7: a normal or unchanged value.
    Normal,
    /// Dark play-time colon during the second half of a second.
    Dark,
}

/// Atlas metadata and palette materials for fixed-width menu numbers.
#[derive(Debug)]
pub struct NumberResource {
    /// Multiplication-mark sprite preceding item quantities in the shop sell list.
    pub multiplication_mark: UiAtlasSprite,
    /// Digit sprites indexed by numeric value `0..=9` for each [`UiArtSet`] context.
    ///
    /// The [`UiArtSet::Low`] sprites sample the `_h` art narrowed by
    /// [`LOW_DIGIT_STRETCH`] on the same quads.
    pub digits: UiArtVariants<[UiAtlasSprite; 10]>,
    /// Material of [`NumberColor::Red`].
    lower_material: Handle<UiGlyphMaterial>,
    /// Material of [`NumberColor::Yellow`].
    higher_material: Handle<UiGlyphMaterial>,
    /// Material used for normal values.
    normal_material: Handle<UiGlyphMaterial>,
    /// Material used for the dark play-time colon.
    dark_material: Handle<UiGlyphMaterial>,
}

impl NumberResource {
    /// Returns the palette material for `color`.
    pub fn material(&self, color: &NumberColor) -> &Handle<UiGlyphMaterial> {
        match color {
            NumberColor::Red => &self.lower_material,
            NumberColor::Yellow => &self.higher_material,
            NumberColor::Normal => &self.normal_material,
            NumberColor::Dark => &self.dark_material,
        }
    }
}

// ---------------------------------------------------------------------------
// Glyph metrics (lifestream-native copy)
// ---------------------------------------------------------------------------

/// Builds fixed-width number metadata from the unified UI atlas.
pub(in crate::resources) fn load_numbers_from_unified_atlas(
    atlas: &UiResourceAtlas,
) -> Result<NumberResource> {
    let lower_material = atlas
        .material_for_battle_window_palette(NUMBER_LOWER_PALETTE_INDEX)
        .ok_or_else(|| anyhow!("lower number palette is missing"))?
        .clone();
    let higher_material = atlas
        .material_for_battle_window_palette(NUMBER_HIGHER_PALETTE_INDEX)
        .ok_or_else(|| anyhow!("higher number palette is missing"))?
        .clone();
    let normal_material = atlas
        .material_for_battle_window_palette(NUMBER_NORMAL_PALETTE_INDEX)
        .ok_or_else(|| anyhow!("normal number palette is missing"))?
        .clone();
    let dark_material = atlas
        .material_for_battle_window_palette(NUMBER_DARK_PALETTE_INDEX)
        .ok_or_else(|| anyhow!("dark number palette is missing"))?
        .clone();
    let digit_sprite = |x| {
        let rect = AtlasRect {
            x,
            y: atlas.battle_window_y_offset(),
            w: NUMBER_SOURCE_WIDTH,
            h: NUMBER_SOURCE_HEIGHT,
        };
        UiAtlasSprite {
            uv: UiAtlasUv::from_rect(
                rect.x as f32 + 0.5,
                rect.y as f32 + 0.5,
                rect.w as f32 - 0.5,
                rect.h as f32 - 1.0,
                atlas.width() as f32,
                atlas.height() as f32,
            ),
            width: NUMBER_DIGIT_WIDTH,
            height: NUMBER_DIGIT_HEIGHT,
        }
    };
    let multiplication_mark_rect = AtlasRect {
        x: atlas
            .btl_win_a_x_offset()
            .saturating_add(MULTIPLICATION_MARK_SOURCE_X),
        y: atlas
            .battle_window_second_row_y_offset()
            .saturating_add(MULTIPLICATION_MARK_SOURCE_Y),
        w: MULTIPLICATION_MARK_SOURCE_SIZE,
        h: MULTIPLICATION_MARK_SOURCE_SIZE,
    };
    let multiplication_mark = UiAtlasSprite {
        uv: UiAtlasUv::from_rect(
            multiplication_mark_rect.x as f32 + 0.5,
            multiplication_mark_rect.y as f32 + 0.5,
            multiplication_mark_rect.w as f32 - 1.0,
            multiplication_mark_rect.h as f32 - 1.0,
            atlas.width() as f32,
            atlas.height() as f32,
        ),
        width: MULTIPLICATION_MARK_DISPLAY_SIZE,
        height: MULTIPLICATION_MARK_DISPLAY_SIZE,
    };
    let high: [UiAtlasSprite; 10] =
        std::array::from_fn(|digit| digit_sprite(16usize.saturating_add(digit.saturating_mul(16))));
    let mut low = high.clone();
    for (sprite, stretch) in low.iter_mut().zip(LOW_DIGIT_STRETCH.iter()) {
        *sprite = sprite.stretched(*stretch);
    }
    let digits = UiArtVariants { high, low };
    info!("Loaded fixed-width number metadata from unified UI atlas");
    Ok(NumberResource {
        multiplication_mark,
        digits,
        lower_material,
        higher_material,
        normal_material,
        dark_material,
    })
}
