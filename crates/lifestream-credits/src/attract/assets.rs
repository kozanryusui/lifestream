//! Loads the startup background, credit artwork and title logo.
//!
//! The attract scene owns these images until exit. Asset loading validates
//! texture dimensions and regions before the view creates its quads.

use super::data::{sprite_definitions, SpriteDefinition};
use lifestream_app::vfs::VFS;
use lifestream_render::model::texture::image_from_tex_palette;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{image::ImageSampler, prelude::*};
use lifestream_formats::TEX;

/// Artwork loaded for the active attract scene.
///
/// Scene entry inserts it after [`AttractAssets::load`]; the view reads its
/// images and sprite definitions until scene exit removes it.
#[derive(Resource)]
pub(super) struct AttractAssets {
    /// Background tiles in top-row then bottom-row order.
    pub backgrounds: Vec<Handle<Image>>,
    /// Name textures in numbered order, with each A texture before B.
    pub names: Vec<Handle<Image>>,
    /// Logo textures in A through D order.
    pub logos: Vec<Handle<Image>>,
    /// Sprite artwork and motion in display order.
    pub sprites: Vec<SpriteDefinition>,
}

impl AttractAssets {
    /// Loads and validates the high-resolution attract artwork through the VFS.
    pub fn load(vfs: &VFS, images: &mut Assets<Image>) -> Result<Self> {
        let mut backgrounds = Vec::new();
        let mut names = Vec::new();
        let mut logos = Vec::new();
        for suffix in ['a', 'b', 'c', 'd', 'e', 'f'] {
            backgrounds.push(load_texture(vfs, images, &format!("opback_{suffix}"))?);
        }
        for number in 1..=8 {
            for suffix in ['a', 'b'] {
                names.push(load_texture(
                    vfs,
                    images,
                    &format!("name{number}_{suffix}"),
                )?);
            }
        }
        for suffix in ['a', 'b', 'c', 'd'] {
            logos.push(load_texture(vfs, images, &format!("ff7logo_{suffix}"))?);
        }
        let sprites = sprite_definitions();
        for sprite in &sprites {
            ensure!(
                sprite.texture < names.len(),
                "credit sprite texture is absent"
            );
            ensure!(
                sprite.source.min.min_element() >= 0.0 && sprite.source.max.max_element() <= 256.0,
                "credit sprite region exceeds its texture"
            );
        }
        Ok(Self {
            backgrounds,
            names,
            logos,
            sprites,
        })
    }
}

/// Loads a palette texture with its opening-artwork dimensions and nearest sampling.
fn load_texture(vfs: &VFS, images: &mut Assets<Image>, name: &str) -> Result<Handle<Image>> {
    let path = format!("ff7/data/cd/{name}.tex");
    let tex = vfs.get_parsed::<TEX>(&path).with_context(|| path.clone())?;
    let width = if matches!(name, "opback_c" | "opback_f") {
        128
    } else {
        256
    };
    ensure!(
        tex.width == width && tex.height == 256,
        "{path} has invalid dimensions"
    );
    let mut image = image_from_tex_palette(&tex, 0).with_context(|| path)?;
    image.sampler = ImageSampler::nearest();
    Ok(images.add(image))
}
