//! UI atlas palette implementation lives here.

use super::*;

/// Builds RGBA palette texture pixels from font rows followed by battle-window rows.
pub(super) fn build_palette_texture_pixels(
    font_palettes: &[Vec<FormatColor>],
    battle_window_palettes: &[Vec<FormatColor>],
    field_helper_palettes: &[Vec<FormatColor>],
    cursor_shadow_palette: &[FormatColor],
    refusal_cross_palette: &[FormatColor],
    layout: &UiAtlasLayout,
) -> anyhow::Result<Vec<u8>> {
    let pixel_count = (UI_GLYPH_PALETTE_TEXTURE_WIDTH as usize)
        .checked_mul(layout.palette_rows)
        .ok_or_else(|| anyhow::anyhow!("UI glyph palette texture dimensions overflow"))?;
    let byte_count = pixel_count
        .checked_mul(UI_GLYPH_PALETTE_BYTES_PER_COLOR)
        .ok_or_else(|| anyhow::anyhow!("UI glyph palette texture byte count overflows"))?;
    let mut pixels = vec![0; byte_count];
    for (row, palette) in font_palettes.iter().enumerate() {
        write_palette_row(&mut pixels, row, palette);
    }
    for (battle_row, palette) in battle_window_palettes.iter().enumerate() {
        write_palette_row(&mut pixels, font_palettes.len() + battle_row, palette);
    }
    let field_helper_base_row = font_palettes
        .len()
        .checked_add(battle_window_palettes.len())
        .ok_or_else(|| anyhow::anyhow!("Field helper palette row offset overflows"))?;
    for (field_helper_row, palette) in field_helper_palettes.iter().enumerate() {
        write_palette_row(
            &mut pixels,
            field_helper_base_row + field_helper_row,
            palette,
        );
    }
    write_palette_row_with_alpha(
        &mut pixels,
        layout.cursor_shadow_palette_row,
        cursor_shadow_palette,
        CURSOR_SHADOW_ALPHA,
    );
    write_palette_row(
        &mut pixels,
        layout.refusal_cross_palette_row,
        refusal_cross_palette,
    );
    Ok(pixels)
}

/// Writes a palette row into RGBA texture memory.
fn write_palette_row(pixels: &mut [u8], row: usize, palette: &[FormatColor]) {
    for (palette_index, color) in palette.iter().enumerate() {
        if palette_index >= UI_GLYPH_PALETTE_TEXTURE_WIDTH as usize {
            break;
        }
        let offset = (row * UI_GLYPH_PALETTE_TEXTURE_WIDTH as usize + palette_index)
            * UI_GLYPH_PALETTE_BYTES_PER_COLOR;
        pixels[offset] = color.r;
        pixels[offset + 1] = color.g;
        pixels[offset + 2] = color.b;
        pixels[offset + 3] = color.a;
    }
}

/// Writes a palette row with a fixed alpha for non-transparent colors.
fn write_palette_row_with_alpha(pixels: &mut [u8], row: usize, palette: &[FormatColor], alpha: u8) {
    for (palette_index, color) in palette.iter().enumerate() {
        if palette_index >= UI_GLYPH_PALETTE_TEXTURE_WIDTH as usize {
            break;
        }
        let offset = (row * UI_GLYPH_PALETTE_TEXTURE_WIDTH as usize + palette_index)
            * UI_GLYPH_PALETTE_BYTES_PER_COLOR;
        pixels[offset] = color.r;
        pixels[offset + 1] = color.g;
        pixels[offset + 2] = color.b;
        pixels[offset + 3] = if color.a > 0 { alpha } else { 0 };
    }
}

/// Uploads an image with the given texture format and filter mode.
pub(super) fn upload_image(
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    format: TextureFormat,
    filter: ImageFilterMode,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        format,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: filter,
        min_filter: filter,
        ..default()
    });
    images.add(image)
}

/// Creates palette-row materials that share the atlas and palette texture.
pub(super) fn create_palette_materials(
    palette_rows: usize,
    atlas_texture: Handle<Image>,
    palette_texture: Handle<Image>,
    materials: &mut Assets<UiGlyphMaterial>,
) -> Vec<Handle<UiGlyphMaterial>> {
    (0..palette_rows)
        .map(|palette_row| {
            materials.add(UiGlyphMaterial::new(
                atlas_texture.clone(),
                palette_texture.clone(),
                palette_row,
            ))
        })
        .collect()
}
