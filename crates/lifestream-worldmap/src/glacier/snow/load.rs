//! Loads repeating Glacier snow artwork.
//!
//! Boot retains two image handles for scene snow channels.

use super::SnowAssets;
use lifestream_render::model::texture::image_from_tex;

use anyhow::Result;
use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use lifestream_formats::TEX;
use lifestream_vfs::VFS;

/// Loads the two repeating Glacier snow atlases.
pub(super) fn load(vfs: &VFS, images: &mut Assets<Image>) -> Result<SnowAssets> {
    let first: TEX = vfs.get_parsed("ff7/data/wm/snow4.tex")?;
    let second: TEX = vfs.get_parsed("ff7/data/wm/snow5.tex")?;
    let mut first = image_from_tex(&first)?;
    let mut second = image_from_tex(&second)?;
    for image in [&mut first, &mut second] {
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            ..default()
        });
    }
    Ok(SnowAssets {
        first: images.add(first),
        second: images.add(second),
    })
}
