//! CPU composition for field background base images lives here.
//!
//! This module owns layer 0 bounds, tagged hybrid pixel conversion, and layer
//! 1 stamp application. It does not create Bevy entities or assets. Runtime
//! systems in [`super::base`] call it when a field loads or when visible stamp
//! sources change.
//!
//! # Coordinate Space
//! - Tile positions use field pixels with positive Y downward.
//! - Composed image positions are texture pixels relative to
//!   [`BaseBackgroundBounds::left`] and [`BaseBackgroundBounds::top`].
//! - Layer 1 stamp positions originate as serialized integer field pixels.

use crate::{
    background::{
        palette::{BACKGROUND_PALETTE_BYTES_PER_COLOR, BACKGROUND_PALETTE_TEXTURE_WIDTH},
        texture::{
            pack_background_direct_pixel, pack_background_paletted_pixel,
            pack_background_transparent_pixel, BackgroundHybridPixel, BackgroundTexture,
            BackgroundTexturePixels, BACKGROUND_HYBRID_BYTES_PER_PIXEL,
        },
        tile::BackgroundStampSource,
    },
    quirks,
};

use lifestream_formats::fld::Layer;
use log::error;
use std::ops::Range;

/// Source width for layer 0 tiles in texture pixels.
const BASE_BACKGROUND_TILE_WIDTH: u32 = 16;

/// Source height for layer 0 tiles in texture pixels.
const BASE_BACKGROUND_TILE_HEIGHT: u32 = 16;

/// Source width for layer 0 tiles in field pixels.
const BASE_BACKGROUND_TILE_WIDTH_FIELD: i32 = 16;

/// Source height for layer 0 tiles in field pixels.
const BASE_BACKGROUND_TILE_HEIGHT_FIELD: i32 = 16;

/// Composed base background image and its field-space bounds.
pub(super) struct BaseBackgroundImage {
    /// Field-space rectangle covered by the image.
    pub(super) bounds: BaseBackgroundBounds,
    /// Tagged hybrid pixels in texture coordinate order.
    pub(super) pixels: Vec<u8>,
}

/// Field-space rectangle covered by the composed layer 0 image.
#[derive(Debug)]
pub(super) struct BaseBackgroundBounds {
    /// Left edge in field pixels.
    pub(super) left: i32,
    /// Top edge in field pixels with positive downward.
    pub(super) top: i32,
    /// Width in field pixels and texture pixels.
    pub(super) width: u32,
    /// Height in field pixels and texture pixels.
    pub(super) height: u32,
}

/// Source information for a layer 0 tile inside the composed image.
#[derive(Debug)]
struct BaseBackgroundTile {
    /// Destination X position in field pixels with positive right.
    x: i16,
    /// Destination Y position in field pixels with positive downward.
    y: i16,
    /// Active palette slot used when source pixels are paletted.
    palette_row: u8,
    /// Decoded `16x16` source texture window for this tile.
    texture: BackgroundTexture,
}

/// Composes layer 0 into a tagged hybrid image.
pub(super) fn compose_base_background(
    field_name: &str,
    layer: &Layer,
    textures: &[Option<BackgroundTexture>],
) -> Option<BaseBackgroundImage> {
    let tiles = collect_base_background_tiles(field_name, layer, textures);
    let bounds = base_background_bounds(layer, &tiles);
    if bounds.width == 0 || bounds.height == 0 {
        error!(
            "Base background creation skipped because layer 0 has invalid size {}x{}",
            bounds.width, bounds.height
        );
        return None;
    }

    let pixels = compose_base_background_image(&bounds, &tiles);
    Some(BaseBackgroundImage { bounds, pixels })
}

/// Rectangle of the composed image in texture pixels, with exclusive right and
/// bottom edges.
#[derive(Clone, Copy, Debug)]
pub(super) struct ImageRegion {
    /// Left edge in texture pixels.
    left: i32,
    /// Top edge in texture pixels.
    top: i32,
    /// Exclusive right edge in texture pixels.
    right: i32,
    /// Exclusive bottom edge in texture pixels.
    bottom: i32,
}

impl ImageRegion {
    /// Returns the image rectangle that a layer 1 stamp covers, clipped to the image.
    pub(super) fn of_stamp(
        stamp_source: &BackgroundStampSource,
        bounds: &BaseBackgroundBounds,
    ) -> Self {
        let left = i32::from(stamp_source.x) - bounds.left;
        let top = i32::from(stamp_source.y) - bounds.top;
        Self {
            left: left.max(0),
            top: top.max(0),
            right: left
                .saturating_add(stamp_source.texture.width as i32)
                .min(bounds.width as i32),
            bottom: top
                .saturating_add(stamp_source.texture.height as i32)
                .min(bounds.height as i32),
        }
    }

    /// Returns the overlap of two regions, or `None` when they do not overlap.
    fn intersection(&self, other: &Self) -> Option<Self> {
        let region = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (region.left < region.right && region.top < region.bottom).then_some(region)
    }
}

/// Recomposes regions of the base image from layer 0 and the visible layer 1 stamps.
///
/// Each region first returns to the layer 0 pixels; the visible stamps then
/// cover it again in draw order. Pixels outside the regions stay unchanged.
/// Returns whether any pixel changed.
pub(super) fn recompose_base_background_regions(
    pixels: &mut [u8],
    original_pixels: &[u8],
    bounds: &BaseBackgroundBounds,
    regions: &[ImageRegion],
    mut stamp_sources: Vec<&BackgroundStampSource>,
    palette_alpha_data: &[u8],
) -> bool {
    stamp_sources.sort_by_key(|stamp_source| stamp_source.draw_order);

    let mut next_pixels = Vec::new();
    let mut changed = false;
    for region in regions {
        let row_width = (region.right - region.left).max(0) as u32;
        let row_bytes = row_width as usize * BACKGROUND_HYBRID_BYTES_PER_PIXEL;
        next_pixels.clear();
        for y in region.top..region.bottom {
            let range = hybrid_byte_range(y as u32 * bounds.width + region.left as u32, row_width);
            if let Some(row) = original_pixels.get(range) {
                next_pixels.extend_from_slice(row);
            }
        }
        for stamp_source in &stamp_sources {
            if let Some(clip) = ImageRegion::of_stamp(stamp_source, bounds).intersection(region) {
                stamp_layer1_tile(
                    &mut next_pixels,
                    region,
                    &clip,
                    bounds,
                    stamp_source,
                    palette_alpha_data,
                );
            }
        }
        for (row, y) in next_pixels
            .chunks(row_bytes.max(1))
            .zip(region.top..region.bottom)
        {
            let range = hybrid_byte_range(y as u32 * bounds.width + region.left as u32, row_width);
            if let Some(destination) = pixels.get_mut(range) {
                if destination != row {
                    destination.clone_from_slice(row);
                    changed = true;
                }
            }
        }
    }
    changed
}

/// Collects renderable layer 0 tiles and their decoded source windows.
fn collect_base_background_tiles(
    field_name: &str,
    layer: &Layer,
    textures: &[Option<BackgroundTexture>],
) -> Vec<BaseBackgroundTile> {
    let mut tiles = Vec::new();
    for (tile_id, tile) in layer.tiles.iter().enumerate() {
        if quirks::background::layer0_tile_is_offscreen_hidden(field_name, tile_id) {
            continue;
        }

        let texture_index = usize::from(tile.texture_index);
        let Some(tile_texture_maybe) = textures.get(texture_index) else {
            error!(
                "Base background tile {} referred to invalid texture index {}",
                tile_id, texture_index
            );
            continue;
        };
        let Some(tile_texture) = tile_texture_maybe.as_ref() else {
            error!(
                "Base background tile {} referred to empty texture {}",
                tile_id, texture_index
            );
            continue;
        };

        let source = match tile_texture.get_subtexture(
            u32::from(tile.source_x),
            u32::from(tile.source_y),
            BASE_BACKGROUND_TILE_WIDTH,
            BASE_BACKGROUND_TILE_HEIGHT,
        ) {
            Ok(source) => source,
            Err(error) => {
                error!(
                    "Failed to get source window for base background tile {}: {}",
                    tile_id, error
                );
                continue;
            }
        };
        tiles.push(BaseBackgroundTile {
            x: tile.position_x,
            y: tile.position_y,
            palette_row: tile.active_palette_index as u8,
            texture: source,
        });
    }

    tiles
}

/// Returns the composed layer 0 rectangle in field-space pixels.
fn base_background_bounds(layer: &Layer, tiles: &[BaseBackgroundTile]) -> BaseBackgroundBounds {
    let mut left = 0;
    let mut top = 0;
    let mut right = i32::from(layer.width);
    let mut bottom = i32::from(layer.height);

    for tile in tiles {
        left = left.min(i32::from(tile.x));
        top = top.min(i32::from(tile.y));
        right = right.max(i32::from(tile.x) + BASE_BACKGROUND_TILE_WIDTH_FIELD);
        bottom = bottom.max(i32::from(tile.y) + BASE_BACKGROUND_TILE_HEIGHT_FIELD);
    }

    let width = if right > left {
        (right - left) as u32
    } else {
        0
    };
    let height = if bottom > top {
        (bottom - top) as u32
    } else {
        0
    };

    BaseBackgroundBounds {
        left,
        top,
        width,
        height,
    }
}

/// Composes all base tiles into a tagged hybrid image buffer.
fn compose_base_background_image(
    bounds: &BaseBackgroundBounds,
    tiles: &[BaseBackgroundTile],
) -> Vec<u8> {
    let byte_count =
        bounds.width as usize * bounds.height as usize * BACKGROUND_HYBRID_BYTES_PER_PIXEL;

    let mut canvas = vec![0; byte_count];
    for tile in tiles {
        let tile_pixels = base_tile_hybrid_pixels(tile);
        paint_base_tile(&mut canvas, bounds, tile, &tile_pixels);
    }

    canvas
}

/// Converts a base tile source window to tagged hybrid pixels.
fn base_tile_hybrid_pixels(tile: &BaseBackgroundTile) -> Vec<u8> {
    let capacity = tile.texture.width as usize
        * tile.texture.height as usize
        * BACKGROUND_HYBRID_BYTES_PER_PIXEL;
    let mut pixels = Vec::<u8>::with_capacity(capacity);

    match &tile.texture.pixels {
        BackgroundTexturePixels::Paletted(source_pixels) => {
            for palette_index in source_pixels {
                pixels.extend_from_slice(&pack_background_paletted_pixel(
                    *palette_index,
                    tile.palette_row,
                ));
            }
        }
        BackgroundTexturePixels::RawRGBA(source_pixels) => {
            for rgba in source_pixels.chunks_exact(4) {
                if rgba[3] < 128 {
                    pixels.extend_from_slice(&pack_background_transparent_pixel());
                    continue;
                }
                pixels.extend_from_slice(&pack_background_direct_pixel(rgba[0], rgba[1], rgba[2]));
            }
        }
    }

    pixels
}

/// Copies a tagged hybrid tile into the composed layer 0 image.
fn paint_base_tile(
    canvas: &mut [u8],
    bounds: &BaseBackgroundBounds,
    tile: &BaseBackgroundTile,
    tile_pixels: &[u8],
) {
    let canvas_width_i32 = bounds.width as i32;
    let canvas_height_i32 = bounds.height as i32;
    let tile_width_i32 = tile.texture.width as i32;

    let tile_left = i32::from(tile.x) - bounds.left;
    let tile_top = i32::from(tile.y) - bounds.top;
    let source_x_start = if tile_left < 0 {
        tile_left.unsigned_abs().min(tile.texture.width)
    } else {
        0
    };
    let destination_x_start = tile_left.max(0);
    let destination_x_end = tile_left
        .saturating_add(tile_width_i32)
        .min(canvas_width_i32);
    if destination_x_start >= destination_x_end {
        return;
    }

    let copy_width = (destination_x_end - destination_x_start) as u32;

    for source_y in 0..tile.texture.height {
        let source_y_i32 = source_y as i32;
        let destination_y = tile_top.saturating_add(source_y_i32);
        if destination_y < 0 || destination_y >= canvas_height_i32 {
            continue;
        }

        let source_pixel_index = source_y * tile.texture.width + source_x_start;
        let destination_pixel_index =
            destination_y as u32 * bounds.width + destination_x_start as u32;

        // Both ranges span `copy_width` pixels, so the slices have equal lengths.
        let source_range = hybrid_byte_range(source_pixel_index, copy_width);
        let destination_range = hybrid_byte_range(destination_pixel_index, copy_width);
        if let (Some(destination), Some(source)) = (
            canvas.get_mut(destination_range),
            tile_pixels.get(source_range),
        ) {
            destination.clone_from_slice(source);
        }
    }
}

/// Copies the visible cutout pixels of a layer 1 stamp that fall inside `clip`
/// into a buffer that holds the pixels of `region`.
///
/// `clip` lies inside `region`; both are image regions in texture pixels.
fn stamp_layer1_tile(
    canvas: &mut [u8],
    region: &ImageRegion,
    clip: &ImageRegion,
    bounds: &BaseBackgroundBounds,
    stamp_source: &BackgroundStampSource,
    palette_alpha_data: &[u8],
) {
    let tile_left = i32::from(stamp_source.x) - bounds.left;
    let tile_top = i32::from(stamp_source.y) - bounds.top;
    let region_width = (region.right - region.left) as u32;
    for y in clip.top..clip.bottom {
        for x in clip.left..clip.right {
            let source_pixel_index = ((y - tile_top) as u32 * stamp_source.texture.width
                + (x - tile_left) as u32) as usize;
            let Some(stamp_pixel) =
                stamp_hybrid_pixel(stamp_source, source_pixel_index, palette_alpha_data)
            else {
                continue;
            };

            let destination_pixel_index =
                (y - region.top) as u32 * region_width + (x - region.left) as u32;
            // The range spans a pixel, so it has the length of `stamp_pixel`.
            let destination_range = hybrid_byte_range(destination_pixel_index, 1);
            if let Some(destination) = canvas.get_mut(destination_range) {
                destination.clone_from_slice(&stamp_pixel);
            }
        }
    }
}

/// Returns the tagged hybrid pixel to stamp for a layer 1 source pixel.
///
/// Returns `None` for transparent pixels and for pixels outside the source data.
fn stamp_hybrid_pixel(
    stamp_source: &BackgroundStampSource,
    source_pixel_index: usize,
    palette_alpha_data: &[u8],
) -> Option<BackgroundHybridPixel> {
    match &stamp_source.texture.pixels {
        BackgroundTexturePixels::Paletted(source_pixels) => {
            let palette_index = *source_pixels.get(source_pixel_index)?;
            if palette_index_is_transparent(
                palette_alpha_data,
                stamp_source.palette_row,
                palette_index,
            ) {
                return None;
            }

            Some(pack_background_paletted_pixel(
                palette_index,
                stamp_source.palette_row,
            ))
        }
        BackgroundTexturePixels::RawRGBA(source_pixels) => {
            let source_byte_start = source_pixel_index * BACKGROUND_HYBRID_BYTES_PER_PIXEL;
            let &[red, green, blue, alpha] = source_pixels
                .get(source_byte_start..source_byte_start + BACKGROUND_HYBRID_BYTES_PER_PIXEL)?
            else {
                return None;
            };
            if alpha < 128 {
                return None;
            }

            Some(pack_background_direct_pixel(red, green, blue))
        }
    }
}

/// Returns whether the active palette marks an indexed source pixel transparent.
///
/// Returns `true` when the palette data has no entry for the pixel.
fn palette_index_is_transparent(
    palette_alpha_data: &[u8],
    palette_slot: u8,
    palette_index: u8,
) -> bool {
    // Palette alpha data is read from the `256x21` active-palette image.
    let alpha_offset = (usize::from(palette_slot) * BACKGROUND_PALETTE_TEXTURE_WIDTH as usize
        + usize::from(palette_index))
        * BACKGROUND_PALETTE_BYTES_PER_COLOR
        + 3;

    // A missing palette entry counts as transparent, so no unknown color is stamped.
    palette_alpha_data
        .get(alpha_offset)
        .is_none_or(|alpha| *alpha < 128)
}

/// Returns the byte range for a run of tagged hybrid pixels.
fn hybrid_byte_range(pixel_start: u32, pixel_count: u32) -> Range<usize> {
    let start = pixel_start as usize * BACKGROUND_HYBRID_BYTES_PER_PIXEL;
    let end = start + pixel_count as usize * BACKGROUND_HYBRID_BYTES_PER_PIXEL;
    start..end
}
