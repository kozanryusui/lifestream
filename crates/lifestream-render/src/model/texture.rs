//! Converts model textures and authored polygon blending for scene loaders.
//!
//! Texture images retain source alpha and repeat outside normalized UV bounds.
//! Disabled-blend overlays receive depth bias so eyes and mouths cover the head.
//! [`IndexedTexture`] keeps palette data so scene systems can recolor a texture at runtime.

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::{common::image::Color, MaterialBlendMode, TEX};

/// Constant alpha for opaque model parts, in normalized channel units.
pub const MATERIAL_ALPHA_OPAQUE: f32 = 1.0;

/// Positive constant depth bias for eye and mouth overlays, in depth-texture units.
///
/// Head overlays can share the head surface depth at high camera zoom.
pub const MODEL_TEXTURE_DEPTH_BIAS: f32 = 2.0;

/// Converts nonempty RGBA texture data with repeating, linear sampling.
pub fn image_from_tex(tex: &TEX) -> Result<Image> {
    image_from_rgba(tex.width, tex.height, tex.rgba_data().to_vec())
}

/// Converts texture data with repeating, linear sampling and colors transparent edge texels.
///
/// A texel with alpha zero takes the average color of the visible texels among
/// its eight neighbours and keeps alpha zero. Neighbours wrap like the repeating
/// sampler. Linear filtering across a transparency edge then changes alpha only,
/// so alpha blending shows no dark or light fringe from the transparent key color.
/// Use it only for alpha-blended materials: additive materials would add the new
/// colors.
pub fn image_from_tex_with_edge_colors(tex: &TEX) -> Result<Image> {
    let (width, height) = (tex.width, tex.height);
    ensure!(width > 0 && height > 0, "invalid model texture size");
    let source = tex.rgba_data();
    let mut pixels = source.to_vec();
    for (index, texel) in pixels.chunks_exact_mut(4).enumerate() {
        if texel.get(3) != Some(&0) {
            continue;
        }
        let (x, y) = (index % width, index / width);
        let mut sum = [0_u32; 3];
        let mut count = 0_u32;
        // Offsets 0 to 2 select rows and columns -1 to +1 around the texel.
        for row in 0..3 {
            for column in 0..3 {
                let neighbour =
                    ((y + height + row - 1) % height) * width + (x + width + column - 1) % width;
                if let Some(&[r, g, b, a]) = source.get(neighbour * 4..neighbour * 4 + 4) {
                    if a != 0 {
                        for (total, channel) in sum.iter_mut().zip([r, g, b]) {
                            *total += u32::from(channel);
                        }
                        count += 1;
                    }
                }
            }
        }
        for (channel, total) in texel.iter_mut().zip(sum) {
            if let Some(average) = total.checked_div(count) {
                *channel = u8::try_from(average).unwrap_or(u8::MAX);
            }
        }
    }
    image_from_rgba(width, height, pixels)
}

/// Converts texture data with repeating, linear sampling and replaces sentinel alpha.
///
/// Texels with decoded alpha `0xfe` take `alpha`; other texels keep their alpha.
pub fn image_from_tex_with_sentinel_alpha(tex: &TEX, alpha: u8) -> Result<Image> {
    let mut pixels = tex.rgba_data().to_vec();
    for texel in pixels.chunks_exact_mut(4) {
        if let Some(texel_alpha) = texel.get_mut(3).filter(|texel_alpha| **texel_alpha == 0xfe) {
            *texel_alpha = alpha;
        }
    }
    image_from_rgba(tex.width, tex.height, pixels)
}

/// Holds the pixel indices and first palette row of an indexed texture for runtime recoloring.
///
/// Scene loaders keep it beside the registered image. A palette write changes
/// [`IndexedTexture::colors`]; [`IndexedTexture::rgba`] then rebuilds the image
/// pixels with the same sentinel-alpha rule as [`image_from_tex_with_sentinel_alpha`].
pub struct IndexedTexture {
    /// Palette index per pixel in row-major order, owned by the scene until teardown.
    indices: Vec<u8>,
    /// First palette row; every pixel index selects one of its entries.
    pub colors: Vec<Color>,
    /// Alpha that replaces palette alpha `0xfe`, in raw channel units.
    sentinel_alpha: u8,
}

impl IndexedTexture {
    /// Captures the indices and first palette of an indexed texture.
    ///
    /// Direct-color textures, textures without palette rows and textures with
    /// pixel indices outside the first row return absence.
    pub fn from_tex(tex: &TEX, sentinel_alpha: u8) -> Option<Self> {
        let indices = tex.palette_indices()?;
        let colors = tex.palette(0)?;
        indices
            .iter()
            .all(|index| usize::from(*index) < colors.len())
            .then(|| Self {
                indices: indices.to_vec(),
                colors: colors.to_vec(),
                sentinel_alpha,
            })
    }

    /// Returns the RGBA8 pixels for the current palette colors.
    pub fn rgba(&self) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(self.indices.len() * 4);
        for index in &self.indices {
            // `from_tex` checks that every index selects a palette entry.
            if let Some(color) = self.colors.get(usize::from(*index)) {
                let alpha = if color.a == 0xfe {
                    self.sentinel_alpha
                } else {
                    color.a
                };
                pixels.extend([color.r, color.g, color.b, alpha]);
            }
        }
        pixels
    }
}

/// Converts a selected indexed texture palette with repeating, linear sampling.
///
/// Direct-color textures have no palette rows and keep their decoded pixels.
/// For indexed textures, a missing palette or malformed pixel indices report an
/// error before image creation.
pub fn image_from_tex_palette(tex: &TEX, palette: usize) -> Result<Image> {
    let pixels = if tex.palette_indices().is_none() {
        tex.rgba_data().to_vec()
    } else {
        tex.to_rgba_with_palette(palette)
            .with_context(|| format!("texture palette {palette} is absent or invalid"))?
    };
    image_from_rgba(tex.width, tex.height, pixels)
}

/// Converts an indexed texture through caller-supplied palette colors with repeating, linear sampling.
///
/// `colors` replaces the texture's palette rows; every pixel index must select
/// one of its entries. Direct-color textures have no indices and report an error.
pub fn image_from_tex_colors(tex: &TEX, colors: &[Color]) -> Result<Image> {
    let indices = tex
        .palette_indices()
        .context("texture has no palette indices")?;
    let mut pixels = Vec::with_capacity(indices.len() * 4);
    for index in indices {
        let color = colors
            .get(usize::from(*index))
            .context("texture pixel index exceeds the supplied palette")?;
        pixels.extend([color.r, color.g, color.b, color.a]);
    }
    image_from_rgba(tex.width, tex.height, pixels)
}

/// Converts nonempty RGBA8 pixels into a repeating image with linear sampling.
fn image_from_rgba(width: usize, height: usize, pixels: Vec<u8>) -> Result<Image> {
    let length = width
        .checked_mul(height)
        .and_then(|v| v.checked_mul(4))
        .context("model texture size overflow")?;
    ensure!(
        length > 0 && length == pixels.len(),
        "invalid model texture pixels"
    );
    let mut image = Image::new(
        Extent3d {
            width: width.try_into()?,
            height: height.try_into()?,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    Ok(image)
}

/// Resolves alpha mode, normalized alpha, and constant depth bias for textured parts.
///
/// Raw blend modes `0` and `1` use `0x80 / 0xff`; mode `3` uses
/// `0x40 / 0xff`. Inverse-source blending is unsupported and returns absence.
pub fn blend(source: &MaterialBlendMode) -> Option<(AlphaMode, f32, f32)> {
    Some(match source {
        MaterialBlendMode::AlphaHalf => (AlphaMode::Blend, 128.0 / 255.0, 0.0),
        MaterialBlendMode::AddHalf => (AlphaMode::Add, 128.0 / 255.0, 0.0),
        MaterialBlendMode::AddQuarter => (AlphaMode::Add, 64.0 / 255.0, 0.0),
        MaterialBlendMode::Disabled => (
            AlphaMode::AlphaToCoverage,
            MATERIAL_ALPHA_OPAQUE,
            MODEL_TEXTURE_DEPTH_BIAS,
        ),
        MaterialBlendMode::InverseSourceAdd => return None,
    })
}
