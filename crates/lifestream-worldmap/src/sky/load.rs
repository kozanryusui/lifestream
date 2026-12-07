//! Loads surface cloud and Meteor artwork with their quad geometry.
//!
//! Source rectangles determine the boot mesh UVs. Scene presentation moves the
//! retained artwork without reopening its textures.

use crate::sky::{quad, SkyArtwork, SkyMaterial, SkyMaterialMode};
use lifestream_render::model::texture::image_from_tex;

use anyhow::Result;
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::TEX;
use lifestream_vfs::VFS;

/// Loads surface cloud and Meteor textures, meshes, and materials.
pub(crate) fn load(
    vfs: &VFS,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SkyMaterial>,
) -> Result<SkyArtwork> {
    let cloud_source: TEX = vfs.get_parsed("ff7/data/wm/wm_kumo.tex")?;
    let meteor_source: TEX = vfs.get_parsed("ff7/data/wm/meteo.tex")?;
    let mut clouds = image_from_tex(&cloud_source)?;
    clouds.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    let meteor = image_from_tex(&meteor_source)?;
    let cloud_size = clouds.size();
    let meteor_size = meteor.size();
    let white = images.add(Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![255; 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    ));
    let clouds = images.add(clouds);
    let meteor = images.add(meteor);
    let cloud_mesh = meshes.add(quad(
        256.0,
        64.0,
        255.0 / cloud_size.x as f32,
        63.0 / cloud_size.y as f32,
    ));
    let meteor_mesh = meshes.add(quad(
        144.0,
        64.0,
        143.0 / meteor_size.x as f32,
        63.0 / meteor_size.y as f32,
    ));
    let cloud_material = materials.add(SkyMaterial {
        tint: Vec4::new(127.0 / 255.0, 127.0 / 255.0, 127.0 / 255.0, 128.0 / 255.0),
        uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
        image: clouds,
        mode: SkyMaterialMode::Artwork,
    });
    let meteor_material = materials.add(SkyMaterial {
        tint: Vec4::new(1.0, 1.0, 1.0, 128.0 / 255.0),
        uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
        image: meteor,
        mode: SkyMaterialMode::Artwork,
    });
    Ok(SkyArtwork {
        white,
        cloud_mesh,
        meteor_mesh,
        cloud_material,
        meteor_material,
    })
}
