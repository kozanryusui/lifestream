//! UI atlas layout implementation lives here.

use super::*;

/// Computed dimensions and row offsets for [`UiResourceAtlas`] construction.
#[derive(Debug, Clone)]
pub(super) struct UiAtlasLayout {
    /// Atlas width in texture pixels.
    pub(super) width: usize,
    /// Atlas height in texture pixels.
    pub(super) height: usize,
    /// Top Y coordinate of the battle-window band in texture pixels.
    pub(super) battle_window_y_offset: usize,
    /// Left X coordinate of the `btl_win_a_h.tex` half in texture pixels.
    pub(super) btl_win_a_x_offset: usize,
    /// Top Y coordinate of the `btl_win_c_h.tex` and `btl_win_d_h.tex` row.
    pub(super) battle_window_second_row_y_offset: usize,
    /// Top Y coordinate of the field-helper band in texture pixels.
    pub(super) field_helper_y_offset: usize,
    /// Number of palette rows copied from `usfont_a_h.tex`.
    pub(super) font_palette_count: usize,
    /// Number of palette rows copied from the battle-window palette authority.
    pub(super) battle_window_palette_count: usize,
    /// Number of palette rows copied from `hand_1.tex`.
    pub(super) field_helper_palette_count: usize,
    /// Number of palette rows in the palette texture.
    pub(super) palette_rows: usize,
    /// Palette row containing cursor shadow colors with alpha `0x80`.
    pub(super) cursor_shadow_palette_row: usize,
    /// Palette row that shows only the red cross of the refused hand.
    pub(super) refusal_cross_palette_row: usize,
}

impl UiAtlasLayout {
    /// Computes atlas texture dimensions and palette row offsets from source textures.
    pub(super) fn from_textures(
        tex_a: &TEX,
        tex_b: &TEX,
        btl_win_a_h: &TEX,
        btl_win_b_h: &TEX,
        btl_win_c_h: &TEX,
        btl_win_d_h: &TEX,
        field_helper: &TEX,
    ) -> anyhow::Result<Self> {
        let font_width = tex_a
            .width
            .checked_add(tex_b.width)
            .ok_or_else(|| anyhow::anyhow!("Split font atlas width overflows"))?;
        for (page_name, page) in [("A", btl_win_a_h), ("C", btl_win_c_h), ("D", btl_win_d_h)] {
            if page.width != btl_win_b_h.width || page.height != btl_win_b_h.height {
                anyhow::bail!(
                    "Battle-window page {} dimensions {}x{} do not match B={}x{}",
                    page_name,
                    page.width,
                    page.height,
                    btl_win_b_h.width,
                    btl_win_b_h.height
                );
            }
        }
        let battle_window_width = btl_win_b_h
            .width
            .checked_add(btl_win_a_h.width)
            .ok_or_else(|| anyhow::anyhow!("Battle-window atlas width overflows"))?;
        let width = font_width.max(battle_window_width).max(field_helper.width);
        let height = tex_a
            .height
            .checked_add(
                btl_win_b_h
                    .height
                    .checked_mul(2)
                    .ok_or_else(|| anyhow::anyhow!("Battle-window atlas height overflows"))?,
            )
            .and_then(|height| height.checked_add(field_helper.height))
            .ok_or_else(|| anyhow::anyhow!("Unified glyph atlas height overflows"))?;
        let battle_window_y_offset = tex_a.height;
        let btl_win_a_x_offset = btl_win_b_h.width;
        let battle_window_second_row_y_offset = battle_window_y_offset
            .checked_add(btl_win_b_h.height)
            .ok_or_else(|| anyhow::anyhow!("Battle-window second row Y offset overflows"))?;
        let field_helper_y_offset = tex_a
            .height
            .checked_add(
                btl_win_b_h
                    .height
                    .checked_mul(2)
                    .ok_or_else(|| anyhow::anyhow!("Battle-window atlas height overflows"))?,
            )
            .ok_or_else(|| anyhow::anyhow!("Field helper atlas Y offset overflows"))?;
        let palette_rows = tex_a
            .palettes()
            .len()
            .checked_add(btl_win_b_h.palettes().len())
            .and_then(|count| count.checked_add(field_helper.palettes().len()))
            .and_then(|count| count.checked_add(2))
            .ok_or_else(|| anyhow::anyhow!("UI glyph palette row count overflows"))?;
        let refusal_cross_palette_row = palette_rows
            .checked_sub(1)
            .ok_or_else(|| anyhow::anyhow!("UI glyph palette row count underflows"))?;
        let cursor_shadow_palette_row = refusal_cross_palette_row
            .checked_sub(1)
            .ok_or_else(|| anyhow::anyhow!("UI glyph palette row count underflows"))?;
        for color in FontColor::all() {
            if color.palette_index() >= tex_a.palettes().len() {
                anyhow::bail!("Font palette for {:?} is unavailable", color);
            }
        }

        Ok(Self {
            width,
            height,
            battle_window_y_offset,
            btl_win_a_x_offset,
            battle_window_second_row_y_offset,
            field_helper_y_offset,
            font_palette_count: tex_a.palettes().len(),
            battle_window_palette_count: btl_win_b_h.palettes().len(),
            field_helper_palette_count: field_helper.palettes().len(),
            palette_rows,
            cursor_shadow_palette_row,
            refusal_cross_palette_row,
        })
    }
}
