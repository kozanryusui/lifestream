//! Loads the submarine HUD sheets and materials.
//!
//! The scene loads `hud.tex` and `text.tex` from `ff7/data/minigame/sub`
//! with each of their eight palettes when it starts and drops them when it
//! ends. The models, terrain and mines come from the executable tables and
//! draw with vertex colors.

use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores},
    texture::image_from_tex_palette,
    ModelLightingMode, ModelMaterial,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::TEX;
use lifestream_vfs::{Language, VFS};

/// Archive directory of the submarine members.
const DIRECTORY: &str = "ff7/data/minigame/sub";
/// Palettes per HUD sheet.
pub(crate) const PALETTES: usize = 8;

/// Holds the loaded submarine assets.
#[derive(Resource)]
pub(crate) struct SubmarineAssets {
    /// `hud.tex` per palette.
    pub hud: Vec<Handle<Image>>,
    /// `text.tex` per palette.
    pub text: Vec<Handle<Image>>,
    /// Material of opaque vertex-colored triangles and lines.
    pub opaque: Handle<ModelMaterial>,
    /// Material of vertex-alpha blended triangles: mine echoes and trails.
    pub translucent: Handle<ModelMaterial>,
}

impl SubmarineAssets {
    /// Loads the sheets and creates the materials.
    pub(crate) fn load(vfs: &VFS, stores: &mut ArchiveStores<'_>) -> Result<Self> {
        let loader = ArchiveLoader::new(vfs, DIRECTORY);
        let mut sheet = |name: &str| -> Result<Vec<Handle<Image>>> {
            let tex: TEX = loader.parsed(name)?;
            (0..PALETTES)
                .map(|palette| Ok(stores.images.add(image_from_tex_palette(&tex, palette)?)))
                .collect()
        };
        // The translated archives prefix the names of their sheets.
        let prefix = match vfs.language {
            Language::En | Language::Ja => "",
            Language::Fr => "f",
            Language::De => "g",
            Language::Es => "s",
        };
        let hud = sheet(&format!("{prefix}hud.tex"))?;
        let text = sheet(&format!("{prefix}text.tex"))?;
        let mut material = |alpha_mode: AlphaMode| {
            let mut material = ModelMaterial::new(alpha_mode, 1.0, 0.0, None);
            material.set_lighting_mode(ModelLightingMode::Unlit);
            stores.materials.add(material)
        };
        Ok(Self {
            hud,
            text,
            opaque: material(AlphaMode::Opaque),
            translucent: material(AlphaMode::Blend),
        })
    }
}
