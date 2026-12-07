//! Exports field layers and tiles as PNG files in the working directory.

use super::background_atlas::{create_texture_atlas, get_layer_canvas_size};
use super::background_blit::blit_tile;
use super::background_canvas::Canvas;

use anyhow::Result;
use lifestream_formats::fld::Tile;
use lifestream_formats::FLD;
use std::path::Path;

/// Exports visible layers and their merged composition.
pub(super) fn export_layers(field: &FLD) -> Result<()> {
    let layer_dimensions: Vec<(usize, usize)> = field
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            l.as_ref()
                .map_or_else(|| (0, 0), |layer| get_layer_canvas_size(i, layer))
        })
        .collect();

    let mut output_merged = Canvas::new(
        *layer_dimensions.iter().map(|(w, _)| w).max().unwrap_or(&0),
        *layer_dimensions.iter().map(|(_, h)| h).max().unwrap_or(&0),
    );

    let textures = create_texture_atlas(field)?;

    for (i, layer) in field.layers.iter().enumerate() {
        let layer = match layer {
            Some(l) => l,
            None => continue,
        };

        //Tile coordinates are measured from the center of the canvas, because why not.
        //TODO: Maybe the canvas has a fixed size?
        let (width, height) = layer_dimensions[i];
        let mut output = Canvas::new(width, height);

        let tiles: Vec<&Tile> = layer.tiles.iter().collect();

        for tile in tiles.iter() {
            if tile.visibility_bitmask != 0 {
                continue;
            }
            blit_tile(&mut output, i, tile, &textures)?;
            blit_tile(&mut output_merged, i, tile, &textures)?;
        }

        image::save_buffer(
            Path::new(&format!("{}_layer{}.png", field.name, i)),
            &output.data,
            width.try_into()?,
            height.try_into()?,
            image::ColorType::Rgba8,
        )?;
    }
    image::save_buffer(
        Path::new(&format!("{}_merged.png", field.name)),
        &output_merged.data,
        output_merged.width.try_into()?,
        output_merged.height.try_into()?,
        image::ColorType::Rgba8,
    )?;
    Ok(())
}

/// Exports each field tile separately.
pub(super) fn export_tiles(field: &FLD) -> Result<()> {
    let layer_dimensions: Vec<(usize, usize)> = field
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            l.as_ref()
                .map_or_else(|| (0, 0), |layer| get_layer_canvas_size(i, layer))
        })
        .collect();

    let textures = create_texture_atlas(field)?;

    for (i, layer) in field.layers.iter().enumerate() {
        let layer = match layer {
            Some(l) => l,
            None => continue,
        };

        //Tile coordinates are measured from the center of the canvas, because why not.
        //TODO: Maybe the canvas has a fixed size?
        let (width, height) = layer_dimensions[i];

        // Tile rendering order is reversed.
        for (k, tile) in layer.tiles.iter().enumerate().rev() {
            let mut output = Canvas::new(width, height);
            blit_tile(&mut output, i, tile, &textures)?;
            image::save_buffer(
                Path::new(&format!(
                    "{}_layer{}_tile{}_group{}.png",
                    field.name, i, k, tile.z_order
                )),
                &output.data,
                width.try_into()?,
                height.try_into()?,
                image::ColorType::Rgba8,
            )?;
        }
    }

    Ok(())
}
