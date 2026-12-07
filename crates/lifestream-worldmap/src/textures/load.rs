//! Loads terrain texture pages and their animation slots.
//!
//! Each map family receives its own catalog. Source images are deduplicated
//! within that family and inserted into Bevy assets during boot.

use crate::{
    catalog::textures::TerrainTexture,
    textures::{TerrainTextureCatalog, TextureSlot},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::world::terrain_textures::TerrainTextureSource;
use lifestream_formats::TEX;
use lifestream_vfs::VFS;
use std::collections::BTreeMap;

/// Loads referenced terrain images and builds their animation slots.
pub(crate) fn load(
    vfs: &VFS,
    catalog: &[TerrainTexture],
    images: &mut Assets<Image>,
) -> Result<TerrainTextureCatalog> {
    let mut images_by_name: BTreeMap<String, (Handle<Image>, Vec2)> = BTreeMap::new();
    let mut slots = Vec::with_capacity(catalog.len());
    for texture in catalog {
        let names: &[&str] = match &texture.source {
            TerrainTextureSource::Static(filename) => std::slice::from_ref(filename),
            TerrainTextureSource::Animated { frames, .. } => frames,
        };
        let mut sequence = Vec::with_capacity(names.len());
        for name in names {
            let stem = name.rsplit_once('.').map_or(*name, |(stem, _)| stem);
            let name = format!("{}.tex", stem.to_ascii_lowercase());
            let frame = if let Some(frame) = images_by_name.get(&name) {
                frame.clone()
            } else {
                let texture: TEX = vfs.get_parsed(format!("ff7/data/wm/{name}"))?;
                let bytes = texture
                    .width
                    .checked_mul(texture.height)
                    .and_then(|pixels| pixels.checked_mul(4))
                    .context("terrain image size overflow")?;
                let pixels = texture.rgba_data();
                ensure!(
                    bytes != 0 && pixels.len() == bytes,
                    "invalid terrain pixels for {name}"
                );
                let mut image = Image::new(
                    Extent3d {
                        width: texture.width.try_into()?,
                        height: texture.height.try_into()?,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    pixels.to_vec(),
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    mag_filter: ImageFilterMode::Linear,
                    min_filter: ImageFilterMode::Linear,
                    ..default()
                });
                let scale = Vec2::ONE / image.size().as_vec2();
                let frame = (images.add(image), scale);
                images_by_name.insert(name, frame.clone());
                frame
            };
            sequence.push(frame);
        }
        let mut sequence = sequence.into_iter();
        let first = sequence.next().context("terrain texture has no frames")?;
        slots.push(TextureSlot {
            origin: Vec2::new(f32::from(texture.origin[0]), f32::from(texture.origin[1])),
            first,
            following: sequence.collect(),
            divisor: texture.divisor,
        });
    }
    Ok(TerrainTextureCatalog { slots })
}
