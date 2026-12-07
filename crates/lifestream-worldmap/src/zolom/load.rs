//! Loads the surface Zolom trail atlas and cutout material.
//!
//! The atlas contains eight 16-pixel tiles. Boot retains its image and material
//! across world entries, and trail presentation borrows the resource.

use crate::render::WorldBlend;
use lifestream_render::model::texture::image_from_tex;
use lifestream_render::model::UnlitMaterial;

use anyhow::Result;
use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use lifestream_formats::TEX;
use lifestream_vfs::VFS;

/// Retains boot-loaded Zolom trail artwork for scene entry.
/// The loader creates it at boot, and trail presentation borrows it on each world entry.
#[derive(Clone, Resource)]
pub(crate) struct ZolomAssets {
    /// Cutout material created from `midg.tex` for trail tiles.
    pub material: Handle<UnlitMaterial>,
    /// Source atlas width and height in texture pixels.
    pub size: Vec2,
}

/// Loads the surface Zolom trail atlas and cutout material.
pub(crate) fn load(
    vfs: &VFS,
    images: &mut Assets<Image>,
    materials: &mut Assets<UnlitMaterial>,
) -> Result<ZolomAssets> {
    let source: TEX = vfs.get_parsed("ff7/data/wm/midg.tex")?;
    let mut image = image_from_tex(&source)?;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    let size = image.size().as_vec2();
    let texture = images.add(image);
    Ok(ZolomAssets {
        material: materials.add(UnlitMaterial {
            base_color_texture: Some(texture),
            // The native stream uses mode 4 with packed vertex RGB 0x808080.
            base_color: Color::srgba_u8(128, 128, 128, 255),
            alpha_mode: WorldBlend::Opaque.alpha_mode(),
            double_sided: true,
        }),
        size,
    })
}
