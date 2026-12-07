//! Prepares large RGBA sheets for drawing at text size.
//!
//! Button and Japanese font sheets hold cells far larger than their size on
//! screen. A mipmap chain keeps them readable when they shrink.

use bevy::{
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};

/// Bytes per texel of the sheets.
const TEXEL: usize = 4;

/// Returns `image` with a box-filtered mipmap chain and a trilinear sampler.
///
/// `image` must hold 8-bit RGBA data with one layer. Other data stays unchanged
/// without mipmaps.
pub(super) fn sheet_image(mut image: Image) -> Image {
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    let extent = image.texture_descriptor.size;
    let (mut width, mut height) = (extent.width as usize, extent.height as usize);
    let Some(mut data) = image.data.take() else {
        return image;
    };
    if data.len() != width * height * TEXEL {
        image.data = Some(data);
        return image;
    }
    let mut start = 0;
    let mut levels = 1;
    while width > 1 || height > 1 {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let mut next = Vec::with_capacity(next_width * next_height * TEXEL);
        for y in 0..next_height {
            for x in 0..next_width {
                for channel in 0..TEXEL {
                    let mut sum = 0;
                    for (source_x, source_y) in [
                        (x * 2, y * 2),
                        ((x * 2 + 1).min(width - 1), y * 2),
                        (x * 2, (y * 2 + 1).min(height - 1)),
                        ((x * 2 + 1).min(width - 1), (y * 2 + 1).min(height - 1)),
                    ] {
                        let index = start + (source_y * width + source_x) * TEXEL + channel;
                        sum += u32::from(data.get(index).copied().unwrap_or(0));
                    }
                    next.push((sum / 4) as u8);
                }
            }
        }
        start = data.len();
        data.extend_from_slice(&next);
        (width, height) = (next_width, next_height);
        levels += 1;
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image
}
