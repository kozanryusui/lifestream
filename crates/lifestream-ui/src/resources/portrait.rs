//! Menu portrait resource loading.
//!
//! Name-entry and later menu screens use standalone character portrait
//! textures from `menu_us.lgp`. This module loads those TEX files during
//! required GUI resource loading and owns their source crop and standard
//! display sizes. Unsupported ids resolve to Cloud's portrait so drawing calls
//! always receive a valid placement.

use crate::{atlas::UiAtlasUv, UiSizeLowRes};
use lifestream_app::vfs::VFS;

use anyhow::Result;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use lifestream_formats::{CharacterId, TEX};

/// Selects a standard menu portrait display size.
#[derive(Debug, Clone, Copy)]
pub enum UiPortraitSize {
    /// Displays a character summary portrait at `40x48` logical UI pixels.
    Summary,
    /// Displays a compact comparison portrait at `20x25.5` logical UI pixels.
    Compact,
    /// Displays a reserve portrait at `33.5x40` logical UI pixels.
    Reserve,
}

/// Describes a portrait texture crop and display dimensions in logical UI pixels.
#[derive(Debug, Clone)]
pub(crate) struct UiPortraitPlacement {
    /// Character portrait image loaded from `menu_us.lgp`.
    pub(crate) texture: Handle<Image>,
    /// Texel-center crop within the `128x128` portrait texture.
    pub(crate) uv: UiAtlasUv,
    /// Display dimensions in logical UI pixels.
    pub(crate) size: UiSizeLowRes,
}

/// Loaded menu portrait image handles.
pub struct PortraitResource {
    /// Cloud portrait image.
    cloud: Handle<Image>,
    /// Barret portrait image.
    barret: Handle<Image>,
    /// Tifa portrait image.
    tifa: Handle<Image>,
    /// Aeris portrait image.
    aeris: Handle<Image>,
    /// Red XIII portrait image.
    red_xiii: Handle<Image>,
    /// Yuffie portrait image.
    yuffie: Handle<Image>,
    /// Cait Sith portrait image.
    cait_sith: Handle<Image>,
    /// Vincent portrait image.
    vincent: Handle<Image>,
    /// Cid portrait image.
    cid: Handle<Image>,
    /// Young Cloud portrait image.
    young_cloud: Handle<Image>,
    /// Sephiroth portrait image.
    sephiroth: Handle<Image>,
    /// Chocobo portrait image.
    chocobo: Handle<Image>,
}

impl PortraitResource {
    /// Returns the texture crop and display dimensions for `character` and `size`.
    pub(crate) fn placement(
        &self,
        character: &CharacterId,
        size: &UiPortraitSize,
    ) -> UiPortraitPlacement {
        let texture = match character {
            CharacterId::Cloud => &self.cloud,
            CharacterId::Barret => &self.barret,
            CharacterId::Tifa => &self.tifa,
            CharacterId::Aeris => &self.aeris,
            CharacterId::RedXIII => &self.red_xiii,
            CharacterId::Yuffie => &self.yuffie,
            CharacterId::CaitSith => &self.cait_sith,
            CharacterId::Vincent => &self.vincent,
            CharacterId::Cid => &self.cid,
            CharacterId::YoungCloud => &self.young_cloud,
            CharacterId::Sephiroth => &self.sephiroth,
            CharacterId::Chocobo => &self.chocobo,
            CharacterId::None | CharacterId::Blocked => &self.cloud,
        };
        let display_size = match size {
            UiPortraitSize::Summary => UiSizeLowRes::new(40, 48),
            UiPortraitSize::Compact => UiSizeLowRes::new(20, 25.5),
            UiPortraitSize::Reserve => UiSizeLowRes::new(33.5, 40),
        };
        UiPortraitPlacement {
            texture: texture.clone(),
            uv: UiAtlasUv::from_texel_center_rect(0, 0, 84, 96, 128, 128),
            size: display_size,
        }
    }
}

/// Loads all menu portrait images from the VFS.
pub(crate) fn load_portraits(vfs: &VFS, images: &mut Assets<Image>) -> Result<PortraitResource> {
    Ok(PortraitResource {
        cloud: load_portrait(vfs, images, "ff7/data/menu/cloud.tex")?,
        barret: load_portrait(vfs, images, "ff7/data/menu/barre.tex")?,
        tifa: load_portrait(vfs, images, "ff7/data/menu/tifa.tex")?,
        aeris: load_portrait(vfs, images, "ff7/data/menu/earith.tex")?,
        red_xiii: load_portrait(vfs, images, "ff7/data/menu/red.tex")?,
        yuffie: load_portrait(vfs, images, "ff7/data/menu/yufi.tex")?,
        cait_sith: load_portrait(vfs, images, "ff7/data/menu/ketc.tex")?,
        vincent: load_portrait(vfs, images, "ff7/data/menu/bins.tex")?,
        cid: load_portrait(vfs, images, "ff7/data/menu/cido.tex")?,
        young_cloud: load_portrait(vfs, images, "ff7/data/menu/pcloud.tex")?,
        sephiroth: load_portrait(vfs, images, "ff7/data/menu/pcefi.tex")?,
        chocobo: load_portrait(vfs, images, "ff7/data/menu/choco.tex")?,
    })
}

/// Loads a portrait TEX file and inserts it into Bevy image assets.
fn load_portrait(vfs: &VFS, images: &mut Assets<Image>, path: &str) -> Result<Handle<Image>> {
    let tex: TEX = vfs.get_parsed(path)?;
    let width = u32::try_from(tex.width)?;
    let height = u32::try_from(tex.height)?;
    let rgba = match tex.to_rgba_with_palette(0) {
        Some(rgba) => rgba,
        None => tex.rgba_data().to_vec(),
    };

    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });

    Ok(images.add(image))
}
