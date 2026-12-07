//! Loads the grounded actor shadow atlas and material.
//!
//! Scene shadows borrow the material handle retained at boot.

use super::material::{WorldShadowMaterial, WorldShadowUniform};
use crate::effects::ShadowAssets;
use lifestream_render::model::texture::image_from_tex;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::TEX;
use lifestream_vfs::VFS;

/// Loads the atlas and material used by grounded actor shadows.
pub(crate) fn load(
    vfs: &VFS,
    images: &mut Assets<Image>,
    materials: &mut Assets<WorldShadowMaterial>,
) -> Result<ShadowAssets> {
    let source: TEX = vfs.get_parsed("ff7/data/wm/shadow.tex")?;
    let image = image_from_tex(&source)?;
    let size = image.size().as_vec2();
    let texture = images.add(image);
    Ok(ShadowAssets {
        // Packed color `0x80404040`: RGB 64 at alpha 128, as display values.
        material: materials.add(WorldShadowMaterial {
            uniform: WorldShadowUniform {
                color: Vec4::new(64.0, 64.0, 64.0, 128.0) / 255.0,
            },
            image: texture,
        }),
        size,
    })
}
