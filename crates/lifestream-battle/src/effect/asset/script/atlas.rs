//! Loads texture-atlas variants and registers palette-bound frame sequences.
//!
//! The IO worker decodes the texture and each variant's geometry. Main-thread
//! registration creates a material per palette and meshes per variant, then
//! binds their combinations. Effect tails retain the resulting asset handles.

use super::AtlasSource;
use crate::effect::{
    asset::blend::EffectBlend,
    asset::sprite::{prepare_atlas, SpriteFrameMeshes},
    recipe::SpriteAssetId,
    sprite::{SpriteFrame, SpriteFramePart},
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{texture::image_from_tex_palette, ModelDepth, ModelMaterial};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::TEX;
use std::{collections::BTreeMap, sync::Arc};

/// Retains decoded atlas variants until main-thread asset registration.
pub(super) struct AtlasBank {
    /// Script-owned blend retained until material registration.
    blend: EffectBlend,
    /// Script-owned depth policy retained until material registration.
    depth: ModelDepth,
    /// Loader-owned geometry in variant declaration and 15 Hz display order.
    variants: Vec<(SpriteAssetId, Vec<SpriteFrameMeshes>)>,
    /// Loader-owned palette images, reused by every variant.
    palettes: Vec<(u8, Image)>,
}

/// Decodes a texture once and constructs geometry once per variant.
pub(super) fn load(vfs: &VFS, source: &AtlasSource) -> Result<AtlasBank> {
    let texture: TEX = vfs.get_parsed(source.texture)?;
    let variants = source
        .variants
        .iter()
        .map(|variant| {
            Ok((
                variant.asset,
                prepare_atlas(
                    source.origin,
                    source.size,
                    source.uv_size,
                    variant.frames,
                    Vec2::new(texture.width as f32, texture.height as f32),
                )?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let palettes = source
        .palettes
        .iter()
        .map(|palette| {
            Ok((
                *palette,
                image_from_tex_palette(&texture, usize::from(*palette))?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(AtlasBank {
        blend: source.blend,
        depth: source.depth,
        variants,
        palettes,
    })
}

impl AtlasBank {
    /// Registers geometry and materials before publishing every bank/palette binding.
    ///
    /// The caller checks that source identities are unique across the definition.
    pub(super) fn register(
        self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ModelMaterial>,
        bindings: &mut BTreeMap<(SpriteAssetId, u8), Arc<[SpriteFrame]>>,
    ) {
        let palettes: Vec<_> = self
            .palettes
            .into_iter()
            .map(|(palette, image)| {
                let texture = images.add(image);
                let material = self.blend.material(Some(texture), &self.depth);
                (palette, materials.add(material))
            })
            .collect();
        for (asset, frames) in self.variants {
            let geometry: Vec<Vec<_>> = frames
                .into_iter()
                .map(|frame| {
                    frame
                        .parts
                        .into_iter()
                        .map(|part| meshes.add(part.mesh))
                        .collect()
                })
                .collect();
            for (palette, material) in &palettes {
                let frames: Vec<_> = geometry
                    .iter()
                    .map(|parts| SpriteFrame {
                        parts: parts
                            .iter()
                            .map(|mesh| SpriteFramePart {
                                mesh: mesh.clone(),
                                material: material.clone(),
                            })
                            .collect(),
                    })
                    .collect();
                bindings.insert((asset, *palette), frames.into());
            }
        }
    }
}
