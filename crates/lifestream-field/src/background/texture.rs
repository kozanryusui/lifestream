//! Background texture decoding and source-window extraction.
//!
//! This module owns the renderer-facing copy of field background
//! texture pages. Overlay rendering uploads the decoded pages once and samples
//! tile source windows through material source rectangles. Base-image
//! composition and stamping request source windows in texture pixels and either
//! preserve paletted windows as palette-index data or preserve direct-color
//! windows as RGBA data. Direct-color formats decode through
//! [`lifestream_formats::common::image::PixelData::decode_rgba`].

use crate::Field;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::common::image::PixelFormat;
use lifestream_formats::fld::Texture;
use log::error;

/// Bytes per pixel in tagged hybrid background textures.
pub(super) const BACKGROUND_HYBRID_BYTES_PER_PIXEL: usize = 4;

/// Hybrid pixel tag for transparent background output.
pub(super) const BACKGROUND_PIXEL_TRANSPARENT: u8 = 0;

/// Hybrid pixel tag for palette-indexed background output.
pub(super) const BACKGROUND_PIXEL_PALETTED: u8 = 1;

/// Hybrid pixel tag for direct RGB background output.
pub(super) const BACKGROUND_PIXEL_DIRECT: u8 = 2;

/// Packed tagged background pixel stored in `Rgba8Uint` textures.
pub(super) type BackgroundHybridPixel = [u8; BACKGROUND_HYBRID_BYTES_PER_PIXEL];

/// Decoded background texture pages for the loaded field.
///
/// The resource is rebuilt during [`crate::FieldPhase::Load`].
/// Base composition and overlay tile creation read the same decoded pages so
/// texture decode work happens once per field load.
#[derive(Resource, Debug, Default)]
pub(super) struct DecodedBackgroundTextures {
    /// Decoded texture pages indexed by texture-page id.
    pub(super) pages: Vec<Option<BackgroundTexture>>,
}

/// Stores decoded pixels from a background texture page.
#[derive(Debug)]
pub enum BackgroundTexturePixels {
    /// Raw RGBA data in texture pixels with four bytes per pixel.
    ///
    /// Direct-color source alpha comes from
    /// [`lifestream_formats::common::image::PixelData::decode_rgba`].
    RawRGBA(Vec<u8>),
    /// Palette indices in texture pixels with 1 byte per pixel.
    Paletted(Vec<u8>),
}

/// Stores a decoded background texture page or source window.
#[derive(Debug)]
pub struct BackgroundTexture {
    /// Width in texture pixels from the field texture page or source window.
    pub(crate) width: u32,
    /// Height in texture pixels from the field texture page or source window.
    pub(crate) height: u32,
    /// Pixel data in texture coordinate order owned by this texture window.
    pub pixels: BackgroundTexturePixels,
}

impl BackgroundTexture {
    /// Creates a background texture from a field texture page.
    pub fn from_raw_texture(texture: &Texture) -> Result<Self> {
        let width = texture.width;
        let height = texture.height;
        let width_u32 = width as u32;
        let height_u32 = height as u32;

        let pixels = match texture.pixel_format {
            PixelFormat::PalettedHalfWidth | PixelFormat::Paletted => {
                BackgroundTexturePixels::Paletted(texture.pixel_data.expand_indices(width, height)?)
            }
            _ => {
                let rgba = texture.pixel_data.decode_rgba(width, height, None)?;
                BackgroundTexturePixels::RawRGBA(rgba.into_vec())
            }
        };

        Ok(Self {
            width: width_u32,
            height: height_u32,
            pixels,
        })
    }

    /// Creates a texture window from the current texture.
    ///
    /// `x`, `y`, `width`, and `height` are measured in texture pixels. The
    /// requested window must stay inside the current texture bounds.
    pub fn get_subtexture(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self> {
        self.validate_subtexture(x, y, width, height)?;

        let (pixel_size, src) = match &self.pixels {
            BackgroundTexturePixels::RawRGBA(pixels) => (4, pixels),
            BackgroundTexturePixels::Paletted(pixels) => (1, pixels),
        };

        let x_usize = x as usize;
        let y_usize = y as usize;
        let width_usize = width as usize;
        let height_usize = height as usize;
        let texture_width = self.width as usize;
        let line_size = width_usize * pixel_size;
        let out_size = height_usize * line_size;
        let mut out = vec![0; out_size];

        for i in 0..height_usize {
            let source_row = ((y_usize + i) * texture_width + x_usize) * pixel_size;
            let destination_row = i * line_size;
            let source_end = source_row + line_size;
            let destination_end = destination_row + line_size;
            out[destination_row..destination_end].copy_from_slice(&src[source_row..source_end]);
        }

        Ok(Self {
            width,
            height,
            pixels: match &self.pixels {
                BackgroundTexturePixels::RawRGBA(_) => BackgroundTexturePixels::RawRGBA(out),
                BackgroundTexturePixels::Paletted(_) => BackgroundTexturePixels::Paletted(out),
            },
        })
    }

    /// Validates that a texture window stays inside this texture.
    ///
    /// `x`, `y`, `width`, and `height` are measured in texture pixels.
    pub fn validate_subtexture(&self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        if x > self.width || y > self.height || width > self.width - x || height > self.height - y {
            return Err(anyhow::anyhow!(
                "Requested subtexture ({}, {}) ({}, {}) window out of range for texture size ({}, {})",
                x,
                y,
                width,
                height,
                self.width,
                self.height
            ));
        }

        Ok(())
    }
}

/// Rebuilds decoded background texture pages for the loaded field.
///
/// Runs during [`crate::FieldPhase::Load`] before base and overlay
/// background entities are created. The decoded pages remain authoritative for
/// CPU base composition, stamp source extraction, and overlay texture uploads
/// until the next field load replaces the resource.
pub(super) fn background_decode_textures(
    mut textures: ResMut<DecodedBackgroundTextures>,
    field: Res<Field>,
) {
    textures.pages = decoded_background_textures(&field);
}

/// Packs a transparent tagged background pixel.
pub(super) fn pack_background_transparent_pixel() -> BackgroundHybridPixel {
    [0, 0, 0, BACKGROUND_PIXEL_TRANSPARENT]
}

/// Packs a paletted tagged background pixel.
pub(super) fn pack_background_paletted_pixel(
    palette_index: u8,
    palette_slot: u8,
) -> BackgroundHybridPixel {
    [palette_index, palette_slot, 0, BACKGROUND_PIXEL_PALETTED]
}

/// Packs a direct RGB tagged background pixel.
pub(super) fn pack_background_direct_pixel(r: u8, g: u8, b: u8) -> BackgroundHybridPixel {
    [r, g, b, BACKGROUND_PIXEL_DIRECT]
}

/// Decodes field background texture pages for tile source lookup.
fn decoded_background_textures(field: &Field) -> Vec<Option<BackgroundTexture>> {
    field
        .fld
        .textures
        .iter()
        .enumerate()
        .map(|(texture_index, maybe_texture)| {
            maybe_texture.as_ref().and_then(|texture| {
                match BackgroundTexture::from_raw_texture(texture) {
                    Ok(converted) => Some(converted),
                    Err(error) => {
                        error!(
                            "Failed to decode background texture {}: {}",
                            texture_index, error
                        );
                        None
                    }
                }
            })
        })
        .collect::<Vec<Option<BackgroundTexture>>>()
}
