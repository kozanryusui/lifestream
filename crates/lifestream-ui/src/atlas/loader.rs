//! UI atlas loader implementation lives here.

use super::*;

/// Loads the shared UI glyph atlas and palette-row materials.
///
/// Called during [`lifestream_app::state::AppState::LoadRequiredResources`] while constructing
/// [`super::resources::GuiResources`]. Later metadata loaders read this atlas
/// to create UVs and select materials.
pub(crate) fn load_resource_atlas(
    vfs: &VFS,
    btl_win_a_h: &TEX,
    btl_win_b_h: &TEX,
    btl_win_c_h: &TEX,
    btl_win_d_h: &TEX,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiGlyphMaterial>,
) -> anyhow::Result<UiResourceAtlas> {
    let tex_a: TEX = vfs.get_parsed(SPLIT_A_PATH)?;
    let tex_b: TEX = vfs.get_parsed(SPLIT_B_PATH)?;
    let field_helper: TEX = vfs.get_parsed(FIELD_HELPER_PATH)?;
    let atlas = create_resource_atlas(
        &tex_a,
        &tex_b,
        btl_win_a_h,
        btl_win_b_h,
        btl_win_c_h,
        btl_win_d_h,
        &field_helper,
        images,
        materials,
    )?;

    info!(
        "UI resource atlas loaded: {}x{}, {} palette rows",
        atlas.width,
        atlas.height,
        atlas.materials_by_palette_row.len(),
    );
    Ok(atlas)
}

/// Creates the unified indexed atlas, palette texture, and palette-row materials.
fn create_resource_atlas(
    tex_a: &TEX,
    tex_b: &TEX,
    btl_win_a_h: &TEX,
    btl_win_b_h: &TEX,
    btl_win_c_h: &TEX,
    btl_win_d_h: &TEX,
    field_helper: &TEX,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiGlyphMaterial>,
) -> anyhow::Result<UiResourceAtlas> {
    if tex_a.height != tex_b.height {
        anyhow::bail!(
            "Split font texture height mismatch: A={}x{}, B={}x{}",
            tex_a.width,
            tex_a.height,
            tex_b.width,
            tex_b.height
        );
    }
    if tex_a.palettes() != tex_b.palettes() {
        warn!("Split font texture palettes differ; using usfont_a_h.tex palettes");
    }
    for color in FontColor::all() {
        if tex_a.palette(color.palette_index()).is_none() {
            anyhow::bail!(
                "usfont_a_h.tex is missing text palette row {} for {:?}",
                color.palette_index(),
                color
            );
        }
    }
    if btl_win_b_h.palette(CLOCK_PALETTE_INDEX).is_none() {
        anyhow::bail!(
            "btl_win_b_h.tex is missing clock palette row {}",
            CLOCK_PALETTE_INDEX
        );
    }
    if btl_win_b_h.palette(CURSOR_HAND_PALETTE_INDEX).is_none() {
        anyhow::bail!(
            "btl_win_b_h.tex is missing cursor hand palette row {}",
            CURSOR_HAND_PALETTE_INDEX
        );
    }
    for palette in FieldHelperPalette::all() {
        if field_helper.palette(palette.index()).is_none() {
            anyhow::bail!(
                "hand_1.tex is missing field helper palette row {}",
                palette.index()
            );
        }
    }
    let Some(cursor_shadow_palette) = btl_win_b_h.palette(CURSOR_SHADOW_PALETTE_INDEX) else {
        anyhow::bail!(
            "btl_win_b_h.tex is missing cursor shadow palette row {}",
            CURSOR_SHADOW_PALETTE_INDEX
        );
    };
    let Some(refused_palette) = btl_win_b_h.palette(CURSOR_REFUSED_PALETTE_INDEX) else {
        anyhow::bail!(
            "btl_win_b_h.tex is missing refused cursor palette row {}",
            CURSOR_REFUSED_PALETTE_INDEX
        );
    };
    let mut refusal_cross_palette = refused_palette.to_vec();
    for (index, color) in refusal_cross_palette.iter_mut().enumerate() {
        if !REFUSAL_CROSS_COLORS.contains(&index) {
            color.a = 0;
        }
    }

    let layout = UiAtlasLayout::from_textures(
        tex_a,
        tex_b,
        btl_win_a_h,
        btl_win_b_h,
        btl_win_c_h,
        btl_win_d_h,
        field_helper,
    )?;
    let atlas_width_u32 = texture_extent_u32(layout.width, "UI glyph atlas width")?;
    let atlas_height_u32 = texture_extent_u32(layout.height, "UI glyph atlas height")?;
    let atlas_pixels = stitch_unified_indices(
        tex_a,
        tex_b,
        btl_win_b_h,
        btl_win_a_h,
        btl_win_c_h,
        btl_win_d_h,
        field_helper,
        &layout,
    )?;
    let palette_pixels = build_palette_texture_pixels(
        tex_a.palettes(),
        btl_win_b_h.palettes(),
        field_helper.palettes(),
        cursor_shadow_palette,
        &refusal_cross_palette,
        &layout,
    )?;
    let palette_height = texture_extent_u32(layout.palette_rows, "UI glyph palette height")?;

    let atlas_texture = upload_image(
        atlas_width_u32,
        atlas_height_u32,
        atlas_pixels,
        TextureFormat::R8Uint,
        ImageFilterMode::Nearest,
        images,
    );
    let palette_texture = upload_image(
        UI_GLYPH_PALETTE_TEXTURE_WIDTH,
        palette_height,
        palette_pixels,
        TextureFormat::Rgba8UnormSrgb,
        ImageFilterMode::Nearest,
        images,
    );
    let materials_by_palette_row = create_palette_materials(
        layout.palette_rows,
        atlas_texture.clone(),
        palette_texture.clone(),
        materials,
    );

    Ok(UiResourceAtlas {
        atlas_texture,
        palette_texture,
        materials_by_palette_row,
        width: atlas_width_u32,
        height: atlas_height_u32,
        battle_window_y_offset: layout.battle_window_y_offset,
        btl_win_a_x_offset: layout.btl_win_a_x_offset,
        battle_window_second_row_y_offset: layout.battle_window_second_row_y_offset,
        field_helper_y_offset: layout.field_helper_y_offset,
        font_palette_count: layout.font_palette_count,
        battle_window_palette_count: layout.battle_window_palette_count,
        field_helper_palette_count: layout.field_helper_palette_count,
        cursor_shadow_palette_row: layout.cursor_shadow_palette_row,
        refusal_cross_palette_row: layout.refusal_cross_palette_row,
    })
}

/// Converts a texture extent to the type required by Bevy image assets.
fn texture_extent_u32(value: usize, label: &str) -> anyhow::Result<u32> {
    u32::try_from(value).map_err(|_| anyhow::anyhow!("{} exceeds u32", label))
}
