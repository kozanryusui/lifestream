//! Supplies the symbols of Cait Sith's Slots reels.
//!
//! Common UI loading decodes `ketcy2a.tex` (256 by 256) and `ketcy2b.tex` (256 by 32)
//! with palette 1 for symbol 0 and palette 2 for the others. Each symbol is a
//! 64 by 96 texture-pixel cell. A cell that starts at V 192 or below continues
//! its last 32 rows at the top of `ketcy2b.tex`.

use lifestream_app::vfs::VFS;
use lifestream_ui::atlas::UiAtlasUv;

use anyhow::{Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::TEX;
use std::array;

/// VFS path of the upper symbol texture.
const UPPER_PATH: &str = "ff7/data/menu/ketcy2a.tex";

/// VFS path of the lower symbol texture that continues cells starting at V 192.
const LOWER_PATH: &str = "ff7/data/menu/ketcy2b.tex";

/// Lists the cell origin of symbols 0 through 5 in upper-texture pixels for reel 0.
///
/// Reels 1 and 2 move symbol 0 to `(64, 0)` and `(128, 0)`.
const CELLS: [(u16, u16); 6] = [(0, 0), (0, 96), (64, 96), (128, 96), (0, 192), (64, 192)];

/// Describes a textured part of a slot symbol.
#[derive(Clone)]
pub struct SlotSymbolPart {
    /// Resource-owned texture decoded with the symbol's palette.
    pub texture: Handle<Image>,
    /// Normalized texture coordinates of the part.
    pub uv: UiAtlasUv,
    /// Downward offset of the part from the symbol top, in logical UI pixels.
    pub offset: f32,
    /// Part height in logical UI pixels; every part is 32 logical pixels wide.
    pub height: f32,
}

/// Holds the slot symbol parts for every reel and symbol.
#[derive(Resource)]
pub struct SlotSymbolSprites {
    /// Parts indexed by reel 0 through 2, then symbol 0 through 5, in drawing order.
    pub symbols: [[Vec<SlotSymbolPart>; 6]; 3],
}

/// Decodes the symbol textures during common UI loading.
pub(super) fn load(vfs: &VFS, images: &mut Assets<Image>) -> Result<SlotSymbolSprites> {
    let upper: TEX = vfs.get_parsed(UPPER_PATH)?;
    let lower: TEX = vfs.get_parsed(LOWER_PATH)?;
    let mut textures = Vec::new();
    for palette in [1, 2] {
        textures.push((
            image(&upper, palette, images)?,
            image(&lower, palette, images)?,
        ));
    }
    let symbols = [0u16, 1, 2].map(|reel| {
        array::from_fn(|symbol| {
            let (u, v) = match (symbol, reel) {
                (0, reel) => (64 * reel, 0),
                (symbol, _) => CELLS.get(symbol).cloned().unwrap_or((0, 0)),
            };
            let Some((upper, lower)) = textures.get(usize::from(symbol != 0)) else {
                return Vec::new();
            };
            let u_min = f32::from(u) / 256.0;
            let u_max = f32::from(u + 64) / 256.0;
            // Rows below V 256 continue in the lower texture.
            let upper_rows = (256 - v).min(96);
            let mut parts = vec![SlotSymbolPart {
                texture: upper.clone(),
                uv: UiAtlasUv {
                    u_min,
                    u_max,
                    v_min: f32::from(v) / 256.0,
                    v_max: f32::from(v + upper_rows) / 256.0,
                },
                offset: 0.0,
                height: f32::from(upper_rows) / 2.0,
            }];
            if upper_rows < 96 {
                parts.push(SlotSymbolPart {
                    texture: lower.clone(),
                    uv: UiAtlasUv {
                        u_min,
                        u_max,
                        v_min: 0.0,
                        v_max: f32::from(96 - upper_rows) / 32.0,
                    },
                    offset: f32::from(upper_rows) / 2.0,
                    height: f32::from(96 - upper_rows) / 2.0,
                });
            }
            parts
        })
    });
    Ok(SlotSymbolSprites { symbols })
}

/// Decodes a texture with the given palette into a nearest-sampled image.
fn image(tex: &TEX, palette: usize, images: &mut Assets<Image>) -> Result<Handle<Image>> {
    let rgba = tex
        .to_rgba_with_palette(palette)
        .with_context(|| format!("slot symbol texture lacks palette {palette}"))?;
    let mut image = Image::new(
        Extent3d {
            width: u32::try_from(tex.width)?,
            height: u32::try_from(tex.height)?,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    Ok(images.add(image))
}
