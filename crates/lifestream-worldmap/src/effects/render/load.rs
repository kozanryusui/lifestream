//! Loads DFX palette images and particle materials.
//!
//! Every palette row receives alpha and additive materials retained at boot.

use super::DFX_PALETTE_COUNT;
use crate::{
    effects::{EffectAssets, PaletteMaterials},
    render::WorldBlend,
};
use lifestream_render::model::UnlitMaterial;

use anyhow::{anyhow, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::TEX;
use lifestream_vfs::VFS;

/// Loads every DFX palette row and its alpha and additive materials.
pub(crate) fn load(
    vfs: &VFS,
    images: &mut Assets<Image>,
    materials: &mut Assets<UnlitMaterial>,
) -> Result<EffectAssets> {
    let source: TEX = vfs.get_parsed("ff7/data/wm/dfx.tex")?;
    let width = source.width.try_into()?;
    let height = source.height.try_into()?;
    let mut rows = Vec::with_capacity(DFX_PALETTE_COUNT);
    for index in 0..DFX_PALETTE_COUNT {
        let pixels = source
            .to_rgba_with_palette(index)
            .with_context(|| format!("invalid DFX palette {index}"))?;
        let mut image = Image::new(
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Nearest,
            min_filter: ImageFilterMode::Nearest,
            ..default()
        });
        let texture = images.add(image);
        rows.push(PaletteMaterials {
            alpha: materials.add(palette_material(texture.clone(), &WorldBlend::Half)),
            additive: materials.add(palette_material(texture, &WorldBlend::Additive)),
        });
    }
    let materials = rows
        .try_into()
        .map_err(|_| anyhow!("DFX palette count mismatch"))?;
    Ok(EffectAssets {
        materials,
        uv_scale: Vec2::new(1.0 / width as f32, 1.0 / height as f32),
    })
}

/// Builds an unlit palette material with the blend's source alpha and alpha mode.
///
/// Particle vertex colors map `0x80` to full intensity. The texture is
/// modulated by the vertex color over `0xff`, so a half-blended particle at
/// `0x80` shows at `128 / 255` of the texel. The additive modes add the texel
/// at half source alpha, which equals the same `0x80 / 0xff` scale.
fn palette_material(texture: Handle<Image>, blend: &WorldBlend) -> UnlitMaterial {
    let intensity = match blend {
        WorldBlend::Half => 128.0 / 255.0,
        _ => 1.0,
    };
    UnlitMaterial {
        base_color_texture: Some(texture),
        base_color: Color::srgba(intensity, intensity, intensity, WorldBlend::SOURCE_ALPHA),
        alpha_mode: blend.alpha_mode(),
        double_sided: true,
    }
}
