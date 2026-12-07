//! Loads the Fort Condor tables, textures and unit models.
//!
//! The scene loads `condor.lgp` from `ff7/data/minigame/condor` when it
//! starts and drops the assets when it ends. Sprite sheets load once per
//! palette row; the unit models load as a mesh list per animation frame.
//!
//! The panel, icon, message and name sheets also load their double-resolution
//! quarters (`*a..d.tex`), which the 640 by 480 renderer of the original
//! draws. The original keeps the same sprite rectangles for every language,
//! and only the quarters match them in every archive: the Japanese 256 by 256
//! sheets shift their glyphs by a row and `eunit01.tex` has one palette. The
//! help image `ehelp1.tim` stays unused.

use crate::data::MODEL_FRAMES;
use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores, MeshPart},
    texture::image_from_tex_palette,
};

use anyhow::{Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::{
    minigame::condor::{CondorCamera, CondorData, CondorWalkmesh},
    Parsable, TEX, TIM,
};
use lifestream_vfs::{Language, VFS};

/// Archive directory of the Fort Condor members.
const DIRECTORY: &str = "ff7/data/minigame/condor";
const MAP_TILES: usize = 8;
/// Model load scale: the module loads the polygons at 16 times their size.
pub(crate) const MODEL_SCALE: f32 = 16.0;

/// Holds the textures of a sprite sheet per palette row.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sheet {
    /// Image per palette row of the 256 by 256 sheet.
    pub palettes: Vec<Handle<Image>>,
    /// Double-resolution quarters in the order top-left, top-right,
    /// bottom-left and bottom-right, each as image per palette row.
    ///
    /// A quarter covers 128 by 128 texels of the sheet at twice the
    /// resolution. A quarter that the archive lacks is empty; a sheet without
    /// quarters has none.
    pub quarters: Vec<Vec<Handle<Image>>>,
}

/// Holds the loaded Fort Condor assets.
#[derive(Resource)]
pub(crate) struct CondorAssets {
    /// Map tiles `map0..7.tex`.
    pub map: Vec<Handle<Image>>,
    /// `eft00.tex`.
    pub effects: Sheet,
    /// `eunit00.tex`.
    pub panels: Sheet,
    /// `eunit01.tex`.
    pub icons: Sheet,
    /// `emes00.tex`.
    pub messages: Sheet,
    /// `emes01.tex`.
    pub names: Sheet,
    /// `mes02.tex`.
    pub messages_japanese: Sheet,
    /// `emes08.tex`.
    pub descriptions: Sheet,
    /// Help image of `ehelp.tim`.
    pub help: Handle<Image>,
    /// Unit model frames by unit type and frame.
    pub models: Vec<Vec<Vec<MeshPart>>>,
}

/// Holds the parsed tables of the archive.
pub(crate) struct CondorTables {
    /// Tables of `data.bin`.
    pub data: CondorData,
    /// Walkmesh of `vert.bin`.
    pub walkmesh: CondorWalkmesh,
    /// Camera of `camera.bin`.
    pub camera: CondorCamera,
}

impl CondorTables {
    /// Parses the tables of the archive.
    pub(crate) fn load(vfs: &VFS) -> Result<Self> {
        let loader = ArchiveLoader::new(vfs, DIRECTORY);
        Ok(Self {
            data: CondorData::parse(&loader.bytes("data.bin")?).context("data.bin")?,
            walkmesh: CondorWalkmesh::parse(&loader.bytes("id.bin")?, &loader.bytes("vert.bin")?)
                .context("vert.bin")?,
            camera: CondorCamera::parse(&loader.bytes("camera.bin")?).context("camera.bin")?,
        })
    }
}

impl CondorAssets {
    /// Loads the textures, the help image and the unit models.
    pub(crate) fn load(vfs: &VFS, stores: &mut ArchiveStores<'_>) -> Result<Self> {
        let mut loader = ArchiveLoader::new(vfs, DIRECTORY);
        let map = (0..MAP_TILES)
            .map(|tile| {
                let image = loader.texture(&format!("map{tile}.tex"), &mut stores.images)?;
                // Neighboring tiles meet edge to edge; clamped sampling keeps
                // the opposite edge out of the border texels.
                if let Some(mut image) = stores.images.get_mut(&image) {
                    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::ClampToEdge,
                        address_mode_v: ImageAddressMode::ClampToEdge,
                        mag_filter: ImageFilterMode::Linear,
                        min_filter: ImageFilterMode::Linear,
                        ..default()
                    });
                }
                Ok(image)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut palettes = |name: &str| -> Result<Vec<Handle<Image>>> {
            let tex: TEX = loader.parsed(name).with_context(|| name.to_owned())?;
            let count = tex.palettes().len().max(1);
            (0..count)
                .map(|palette| {
                    let mut image = image_from_tex_palette(&tex, palette)?;
                    // Sprites at a sheet edge must not sample the opposite edge.
                    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::ClampToEdge,
                        address_mode_v: ImageAddressMode::ClampToEdge,
                        mag_filter: ImageFilterMode::Linear,
                        min_filter: ImageFilterMode::Linear,
                        ..default()
                    });
                    Ok(stores.images.add(image))
                })
                .collect()
        };
        let mut sheet = |name: &str, quartered: bool| -> Result<Sheet> {
            let quarters = if quartered {
                ["a", "b", "c", "d"]
                    .iter()
                    .map(|letter| {
                        let member = format!("{name}{letter}.tex");
                        if vfs.file_exists(format!("{DIRECTORY}/{member}")) {
                            palettes(&member)
                        } else {
                            Ok(Vec::new())
                        }
                    })
                    .collect::<Result<Vec<_>>>()?
            } else {
                Vec::new()
            };
            Ok(Sheet {
                palettes: palettes(&format!("{name}.tex"))?,
                quarters,
            })
        };
        let effects = sheet("eft00", false)?;
        // The archive of each language prefixes the names of its text sheets.
        let prefix = match vfs.language {
            Language::En | Language::Ja => "e",
            Language::Fr => "f",
            Language::De => "d",
            Language::Es => "s",
        };
        let panels = sheet(&format!("{prefix}unit00"), true)?;
        let icons = sheet(&format!("{prefix}unit01"), true)?;
        let messages = sheet(&format!("{prefix}mes00"), true)?;
        let names = sheet(&format!("{prefix}mes01"), true)?;
        // The original draws these two sheets at 256 by 256 in both renderers.
        let messages_japanese = sheet("mes02", false)?;
        let descriptions = sheet(&format!("{prefix}mes08"), false)?;
        let tim =
            TIM::from_bytes(&loader.bytes(&format!("{prefix}help.tim"))?).context("ehelp.tim")?;
        let help = stores.images.add(image_from_tim(&tim)?);
        let models = load_models(&mut loader, stores)?;
        Ok(Self {
            map,
            effects,
            panels,
            icons,
            messages,
            names,
            messages_japanese,
            descriptions,
            help,
            models,
        })
    }
}

/// Loads the unit model frames: type `t` owns the next `MODEL_FRAMES[t]`
/// members in name order `aa`, `ab`, ... `zz`.
fn load_models(
    loader: &mut ArchiveLoader<'_>,
    stores: &mut ArchiveStores<'_>,
) -> Result<Vec<Vec<Vec<MeshPart>>>> {
    let mut index = 0u32;
    let mut models = Vec::with_capacity(MODEL_FRAMES.len());
    for frames in MODEL_FRAMES {
        let mut list = Vec::with_capacity(usize::from(frames));
        for _ in 0..frames {
            let name = model_name(index);
            let parts = loader
                .resource_parts(&name, 0, MODEL_SCALE)
                .with_context(|| format!("model {name}"))?;
            let parts = loader.register(parts, stores)?;
            for part in &parts {
                if let Some(mut material) = stores.materials.get_mut(&part.material) {
                    material.cull = false;
                }
            }
            list.push(parts);
            index += 1;
        }
        models.push(list);
    }
    Ok(models)
}

/// Returns the member name of a model index: two letters, the first counting
/// in steps of 26.
fn model_name(index: u32) -> String {
    let first = char::from(b'a' + (index / 26) as u8);
    let second = char::from(b'a' + (index % 26) as u8);
    format!("{first}{second}")
}

/// Converts a TIM image with its first palette row into an image with
/// nearest sampling.
fn image_from_tim(tim: &TIM) -> Result<Image> {
    let rgba = tim.decode_rgba(0)?;
    let mut image = Image::new(
        Extent3d {
            width: u32::try_from(rgba.width)?,
            height: u32::try_from(rgba.height)?,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba.data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // The help image covers the view with opaque pixels; color `0` stays
    // black instead of transparent.
    if let Some(data) = image.data.as_mut() {
        for texel in data.chunks_exact_mut(4) {
            if let Some(alpha) = texel.get_mut(3) {
                *alpha = 0xff;
            }
        }
    }
    Ok(image)
}
