//! Loads standalone textures declared beside effect timelines.
//!
//! IO loading decodes the selected palette row of the texture itself or of
//! another texture that supplies the rows. Registration retains the image and
//! its dimensions for pixel-space UV binding. Controllers borrow image handles;
//! the scene definition owns the texture through its cached asset bindings.

use crate::effect::recipe::TextureAssetId;
use lifestream_app::vfs::VFS;
use lifestream_render::model::texture::{image_from_tex_colors, image_from_tex_palette};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::TEX;

/// Declares a standalone texture and its palette row.
#[derive(Debug)]
pub struct TextureSource {
    /// Script-owned texture identity, unique among standalone textures.
    pub asset: TextureAssetId,
    /// Script-owned VFS texture path.
    pub texture: &'static str,
    /// Script-owned zero-based palette row selected during image decoding.
    pub palette: usize,
}

/// Declares a standalone texture whose pixel indices read a palette row of another texture.
///
/// This is the original's shared palette memory: an indexed image can select
/// palette rows that a texture loaded beside it supplies.
#[derive(Debug)]
pub struct PaletteTextureSource {
    /// Script-owned texture identity, unique among standalone textures.
    pub asset: TextureAssetId,
    /// Script-owned VFS path of the indexed texture that supplies the pixel indices.
    pub texture: &'static str,
    /// Script-owned VFS path of the texture that supplies the palette rows.
    pub palettes: &'static str,
    /// Script-owned zero-based palette row of [`PaletteTextureSource::palettes`].
    pub palette: usize,
}

/// Retains a registered image and its UV coordinate dimensions.
pub struct EffectTexture {
    /// Definition-owned image handle retained through cache ownership.
    pub image: Handle<Image>,
    /// Definition-owned positive width and height in texture pixels.
    pub size: UVec2,
}

/// Decodes a texture palette before main-thread registration.
pub(super) fn load(vfs: &VFS, source: &TextureSource) -> Result<Image> {
    let texture: TEX = vfs.get_parsed(source.texture)?;
    let image = image_from_tex_palette(&texture, source.palette)?;
    ensure!(
        image.width() > 0 && image.height() > 0,
        "effect texture dimensions are empty"
    );
    Ok(image)
}

/// Decodes a texture's pixel indices through another texture's palette row before main-thread registration.
///
/// The pixel texture's header selects the index 0 color key. The palette
/// texture's own key does not apply, so a borrowed row keeps its stored index 0
/// alpha when the pixel texture has no key.
pub(super) fn load_with_palette(vfs: &VFS, source: &PaletteTextureSource) -> Result<Image> {
    let texture: TEX = vfs.get_parsed(source.texture)?;
    let palettes: TEX = vfs.get_parsed(source.palettes)?;
    let mut colors = palettes
        .stored_palette(source.palette)
        .context("effect texture palette row is absent")?
        .to_vec();
    if let Some(first) = colors
        .first_mut()
        .filter(|_| texture.color_key.keys(source.palette))
    {
        first.a = 0;
    }
    let image = image_from_tex_colors(&texture, &colors)?;
    ensure!(
        image.width() > 0 && image.height() > 0,
        "effect texture dimensions are empty"
    );
    Ok(image)
}
