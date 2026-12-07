//! UI atlas stitch implementation lives here.

use super::*;

/// Stitches UI source indices into the shared atlas buffer.
pub(super) fn stitch_unified_indices(
    tex_a: &TEX,
    tex_b: &TEX,
    btl_win_b_h: &TEX,
    btl_win_a_h: &TEX,
    btl_win_c_h: &TEX,
    btl_win_d_h: &TEX,
    field_helper: &TEX,
    layout: &UiAtlasLayout,
) -> anyhow::Result<Vec<u8>> {
    let indices_a = palette_indices(tex_a, SPLIT_A_PATH)?;
    let indices_b = palette_indices(tex_b, SPLIT_B_PATH)?;
    let indices_btl_b = palette_indices(btl_win_b_h, BTL_WIN_B_H_PATH)?;
    let indices_btl_a = palette_indices(btl_win_a_h, BTL_WIN_A_H_PATH)?;
    let indices_btl_c = palette_indices(btl_win_c_h, BTL_WIN_C_H_PATH)?;
    let indices_btl_d = palette_indices(btl_win_d_h, BTL_WIN_D_H_PATH)?;
    let indices_field_helper = palette_indices(field_helper, FIELD_HELPER_PATH)?;
    let atlas_len = layout
        .width
        .checked_mul(layout.height)
        .ok_or_else(|| anyhow::anyhow!("Unified glyph atlas dimensions overflow"))?;
    let mut atlas = vec![0u8; atlas_len];

    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_a,
        tex_a.width,
        tex_a.height,
        0,
        0,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_b,
        tex_b.width,
        tex_b.height,
        tex_a.width,
        0,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_btl_b,
        btl_win_b_h.width,
        btl_win_b_h.height,
        0,
        layout.battle_window_y_offset,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_btl_a,
        btl_win_a_h.width,
        btl_win_a_h.height,
        layout.btl_win_a_x_offset,
        layout.battle_window_y_offset,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_btl_c,
        btl_win_c_h.width,
        btl_win_c_h.height,
        0,
        layout.battle_window_second_row_y_offset,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_btl_d,
        btl_win_d_h.width,
        btl_win_d_h.height,
        layout.btl_win_a_x_offset,
        layout.battle_window_second_row_y_offset,
    )?;
    copy_indices(
        &mut atlas,
        layout.width,
        layout.height,
        indices_field_helper,
        field_helper.width,
        field_helper.height,
        0,
        layout.field_helper_y_offset,
    )?;

    Ok(atlas)
}

/// Returns raw palette indices for an indexed TEX file.
fn palette_indices<'a>(tex: &'a TEX, path: &str) -> anyhow::Result<&'a [u8]> {
    tex.palette_indices()
        .ok_or_else(|| anyhow::anyhow!("{} is not an indexed TEX texture", path))
}

/// Copies indexed source pixels into the atlas at the given destination.
fn copy_indices(
    atlas: &mut [u8],
    atlas_width: usize,
    atlas_height: usize,
    source: &[u8],
    source_width: usize,
    source_height: usize,
    dest_x: usize,
    dest_y: usize,
) -> anyhow::Result<()> {
    let required_source_len = source_width
        .checked_mul(source_height)
        .ok_or_else(|| anyhow::anyhow!("Indexed source dimensions overflow"))?;
    let required_atlas_len = atlas_width
        .checked_mul(atlas_height)
        .ok_or_else(|| anyhow::anyhow!("Indexed atlas dimensions overflow"))?;
    if atlas.len() < required_atlas_len {
        anyhow::bail!(
            "Indexed atlas length {} is shorter than expected {}x{}",
            atlas.len(),
            atlas_width,
            atlas_height
        );
    }
    if source.len() < required_source_len {
        anyhow::bail!(
            "Indexed source length {} is shorter than expected {}x{}",
            source.len(),
            source_width,
            source_height
        );
    }
    let dest_right = dest_x
        .checked_add(source_width)
        .ok_or_else(|| anyhow::anyhow!("Indexed source destination X overflows"))?;
    let dest_bottom = dest_y
        .checked_add(source_height)
        .ok_or_else(|| anyhow::anyhow!("Indexed source destination Y overflows"))?;
    if dest_right > atlas_width || dest_bottom > atlas_height {
        anyhow::bail!(
            "Indexed source {}x{} at {},{} exceeds atlas {}x{}",
            source_width,
            source_height,
            dest_x,
            dest_y,
            atlas_width,
            atlas_height
        );
    }

    for y in 0..source_height {
        let source_start = y * source_width;
        let source_end = source_start + source_width;
        let dest_start = (dest_y + y) * atlas_width + dest_x;
        let dest_end = dest_start + source_width;
        atlas[dest_start..dest_end].copy_from_slice(&source[source_start..source_end]);
    }
    Ok(())
}
