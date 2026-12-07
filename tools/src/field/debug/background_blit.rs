//! Composites field tiles into centered RGBA export canvases.

use super::background_atlas::{layer_tile_dimensions, TextureAtlas};
use super::background_canvas::Canvas;

use anyhow::{anyhow, Result};
use lifestream_formats::fld::{Tile, TileBlendMode};
use log::warn;

/// Composites a tile at its field-pixel position with its selected blend mode.
pub(super) fn blit_tile(
    canvas: &mut Canvas,
    layer_index: usize,
    tile: &Tile,
    textures: &TextureAtlas,
) -> Result<()> {
    let blend_function = match (tile.alternate_texture_page, &tile.blend_mode) {
        (false, _) => blend_none,
        (true, TileBlendMode::Blend) => blend_none,
        (true, TileBlendMode::Add) => blend_add,
        (true, TileBlendMode::Subtract) => blend_subtract,
        (true, TileBlendMode::AddQuarter) => blend_add_quarter,
        (true, TileBlendMode::None) => blend_none,
        (true, _) => {
            warn!("Unknown blend mode {:?}", tile.blend_mode);
            blend_none
        }
    };

    let tile_x: usize = (canvas.center_x() as isize + tile.position_x as isize).try_into()?;
    let tile_y: usize = (canvas.center_y() as isize + tile.position_y as isize).try_into()?;

    let (tile_width, tile_height) = layer_tile_dimensions(layer_index);

    let (texture_index, texture_x, texture_y) = if tile.alternate_texture_page {
        (tile.texture_index2, tile.source_x2, tile.source_y2)
    } else {
        (tile.texture_index, tile.source_x, tile.source_y)
    };

    let texture = match textures.get(&(texture_index, tile.active_palette_index)) {
        Some(t) => t,
        None => {
            return Err(anyhow!(
                "Invalid texture atlas reference: texture index {}, palette index {}",
                texture_index,
                tile.active_palette_index
            ))
        }
    };

    let subtexture = texture.get_subtexture(
        texture_x as usize,
        texture_y as usize,
        tile_width,
        tile_height,
    )?;

    let slice_width = tile_width * 4;
    let src = subtexture.pixel_data.bytes();
    for k in 0..tile_height {
        let offset_dest = ((tile_y + k) * canvas.width + tile_x) * 4;
        let offset_src = k * slice_width;

        for j in 0..tile_width {
            let src_pixels = &src[offset_src + 4 * j..offset_src + 4 * j + 4];
            let dest_pixels = &mut canvas.data[offset_dest + 4 * j..offset_dest + 4 * j + 4];

            if src_pixels[3] == 0 {
                continue;
            }

            dest_pixels[0] = blend_function(dest_pixels[0], src_pixels[0]);
            dest_pixels[1] = blend_function(dest_pixels[1], src_pixels[1]);
            dest_pixels[2] = blend_function(dest_pixels[2], src_pixels[2]);
            dest_pixels[3] = 255;
        }
    }
    Ok(())
}

/// Replaces a destination channel with the source.
fn blend_none(_c1: u8, c2: u8) -> u8 {
    c2
}

/// Adds source and destination channels with saturation.
fn blend_add(c1: u8, c2: u8) -> u8 {
    c1.saturating_add(c2)
}

/// Subtracts the source channel with saturation.
fn blend_subtract(c1: u8, c2: u8) -> u8 {
    c1.saturating_sub(c2)
}

/// Combines half destination with quarter source intensity.
fn blend_add_quarter(c1: u8, c2: u8) -> u8 {
    c1 / 2 + c2 / 4
}
