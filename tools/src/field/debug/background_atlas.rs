//! Resolves tile textures and layer export dimensions.

use anyhow::{anyhow, Result};
use lifestream_formats::fld::{Layer, Texture};
use lifestream_formats::FLD;
use std::collections::HashMap;

/// Maps texture and palette indices to resolved RGBA textures.
pub(super) type TextureAtlas = HashMap<(u16, u16), Texture>;

/// Returns the output canvas size for one background layer in field pixels.
pub(super) fn get_layer_canvas_size(layer_index: usize, layer: &Layer) -> (usize, usize) {
    let (tile_width, tile_height) = layer_tile_dimensions(layer_index);
    let min_x = layer
        .tiles
        .iter()
        .map(|t| t.position_x)
        .min()
        .unwrap_or(0)
        .abs();
    let min_y = layer
        .tiles
        .iter()
        .map(|t| t.position_y)
        .min()
        .unwrap_or(0)
        .abs();
    let max_x = layer
        .tiles
        .iter()
        .map(|t| t.position_x + tile_width as i16)
        .max()
        .unwrap_or(0)
        .abs();
    let max_y = layer
        .tiles
        .iter()
        .map(|t| t.position_y + tile_height as i16)
        .max()
        .unwrap_or(0)
        .abs();
    (max_x.max(min_x) as usize * 2, max_y.max(min_y) as usize * 2)
}

/// Returns fixed tile source dimensions for a background layer in texture pixels.
pub(super) fn layer_tile_dimensions(layer_index: usize) -> (usize, usize) {
    if layer_index < 2 {
        (16, 16)
    } else {
        (32, 32)
    }
}

/// Resolves texture and palette pairs referenced by field tiles.
pub(super) fn create_texture_atlas(field: &FLD) -> Result<TextureAtlas> {
    let mut textures = TextureAtlas::new();

    for layer in field.layers.iter() {
        let layer = match layer {
            Some(l) => l,
            None => continue,
        };

        for tile in layer.tiles.iter() {
            let (texture_index, _, _) = if tile.alternate_texture_page {
                (tile.texture_index2, tile.source_x2, tile.source_y2)
            } else {
                (tile.texture_index, tile.source_x, tile.source_y)
            };

            let palette_index = tile.active_palette_index;

            if textures.contains_key(&(texture_index, palette_index)) {
                continue;
            }

            let palette = field.palette.get(palette_index as usize).ok_or(anyhow!(
                "Tile referred to invalid pallet index {}",
                palette_index
            ))?;
            let texture = field
                .textures
                .get(texture_index as usize)
                .ok_or(anyhow!(
                    "Tile referred to invalid texture index {}",
                    texture_index
                ))?
                .as_ref()
                .ok_or(anyhow!("Tile referred to empty texture {}", texture_index))?
                .apply_palette(palette)?;

            textures.insert((texture_index, palette_index), texture);
        }
    }
    Ok(textures)
}
