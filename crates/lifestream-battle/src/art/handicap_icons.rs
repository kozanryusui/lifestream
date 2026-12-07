//! Supplies the Battle Square handicap icons.
//!
//! Common UI loading decodes `coloa.tex`, `colob.tex` and `coloc.tex`, which
//! form a virtual 320 by 320 texture: `coloa` covers X and Y below 256, `colob`
//! the column from X 256 and `coloc` the row from Y 256. Icon `id` is the 64 by
//! 64 cell at `(64 * (id % 5), 64 * (id / 5))`, decoded with its own palette.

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

/// VFS paths of the textures covering the virtual texture's main area, right column and bottom row.
const PATHS: [&str; 3] = [
    "ff7/data/menu/coloa.tex",
    "ff7/data/menu/colob.tex",
    "ff7/data/menu/coloc.tex",
];

/// Lists the palette of icons 0 through 23.
const PALETTES: [u8; 24] = [
    2, 3, 4, 5, 6, 7, 9, 8, 9, 9, 8, 0, 13, 10, 11, 9, 0, 0, 0, 0, 0, 0, 1, 12,
];

/// Defines the icon edge in texture pixels.
const CELL: usize = 64;

/// Defines the edge of `coloa.tex` and the start of the right column and bottom row.
const MAIN: usize = 256;

/// Holds the Battle Square handicap icons.
#[derive(Resource)]
pub struct HandicapIconSprites {
    /// Images indexed by icon id 0 through 23, each 64 by 64 texture pixels.
    pub icons: Vec<Handle<Image>>,
    /// Normalized texture coordinates covering a whole icon image.
    pub uv: UiAtlasUv,
}

/// Decodes the icon textures during common UI loading.
pub(super) fn load(vfs: &VFS, images: &mut Assets<Image>) -> Result<HandicapIconSprites> {
    let textures = PATHS
        .iter()
        .map(|path| vfs.get_parsed::<TEX>(path))
        .collect::<Result<Vec<_>>>()?;
    let mut icons = Vec::with_capacity(PALETTES.len());
    for (id, palette) in PALETTES.iter().enumerate() {
        let (x, y) = (CELL * (id % 5), CELL * (id / 5));
        // Origins outside the main area select the right column or the bottom row.
        let (texture, x, y) = match (x < MAIN, y < MAIN) {
            (true, true) => (0, x, y),
            (false, true) => (1, x - MAIN, y),
            (_, false) => (2, x, y - MAIN),
        };
        let tex = textures
            .get(texture)
            .context("handicap texture is absent")?;
        let rgba = tex
            .to_rgba_with_palette(usize::from(*palette))
            .with_context(|| format!("handicap texture lacks palette {palette}"))?;
        let mut pixels = Vec::with_capacity(CELL * CELL * 4);
        for row in y..y + CELL {
            let start = (row * tex.width + x) * 4;
            let line = rgba
                .get(start..start + CELL * 4)
                .context("handicap icon lies outside its texture")?;
            pixels.extend_from_slice(line);
        }
        let mut image = Image::new(
            Extent3d {
                width: CELL as u32,
                height: CELL as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::all(),
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Nearest,
            min_filter: ImageFilterMode::Nearest,
            ..default()
        });
        icons.push(images.add(image));
    }
    let edge = CELL as f32;
    Ok(HandicapIconSprites {
        icons,
        uv: UiAtlasUv::from_rect(0.0, 0.0, edge, edge, edge, edge),
    })
}
