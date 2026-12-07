//! Loads the Speed Square ride data and textures.
//!
//! The scene loads everything from `ff7/data/minigame/coaster` when it
//! starts and drops it when it ends.

use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores},
    texture::blend,
    ModelLightingMode, ModelMaterial,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::{minigame::coaster::CoasterData, MaterialBlendMode};
use lifestream_vfs::VFS;
use std::sync::Arc;

/// Archive directory of the Speed Square members.
const DIRECTORY: &str = "ff7/data/minigame/coaster";

/// Holds the loaded ride assets.
#[derive(Resource)]
pub(crate) struct CoasterAssets {
    /// Ride data.
    pub data: Arc<CoasterData>,
    /// Material of the opaque world and model triangles.
    pub opaque: Handle<ModelMaterial>,
    /// Material of the additive world and model triangles.
    pub additive: Handle<ModelMaterial>,
    /// Material of the rail quads.
    pub rail: Handle<ModelMaterial>,
    /// Sight texture.
    pub sight: Handle<Image>,
    /// Beam textures.
    pub beams: [Handle<Image>; 3],
    /// Score label and digit texture.
    pub score: Handle<Image>,
    /// Score box texture.
    pub score_box: Handle<Image>,
    /// Power frame texture.
    pub frame: Handle<Image>,
    /// Pause label texture.
    pub pause: Handle<Image>,
}

impl CoasterAssets {
    /// Loads the ride data and the textures.
    pub(crate) fn load(vfs: &VFS, stores: &mut ArchiveStores<'_>) -> Result<Self> {
        let mut loader = ArchiveLoader::new(vfs, DIRECTORY);
        let data = CoasterData::parse(&loader.bytes("xbinadr.bin")?, &loader.bytes("xbin.bin")?)?;
        let mut texture = |name: &str| loader.texture(name, &mut stores.images);
        let sight = texture("sight.tex")?;
        let beams = [
            texture("beam1.tex")?,
            texture("beam2.tex")?,
            texture("beam3.tex")?,
        ];
        let score = texture("score.tex")?;
        let score_box = texture("co1.tex")?;
        let frame = texture("waku2.tex")?;
        let pause = texture("pause.tex")?;
        let rail_texture = texture("rail.tex")?;
        let mut material = |mode: MaterialBlendMode, texture: Option<Handle<Image>>, cull: bool| {
            let (alpha_mode, alpha, bias) = blend(&mode).unwrap_or((AlphaMode::Opaque, 1.0, 0.0));
            // Blend mode 1 adds with `GL_ONE, GL_ONE`; the vertex alpha does
            // not scale it.
            let alpha = if mode == MaterialBlendMode::AddHalf {
                1.0
            } else {
                alpha
            };
            let mut material = ModelMaterial::new(alpha_mode, alpha, bias, texture);
            material.set_lighting_mode(ModelLightingMode::Unlit);
            material.cull = cull;
            stores.materials.add(material)
        };
        Ok(Self {
            data: Arc::new(data),
            // The ride culls back faces of every triangle.
            opaque: material(MaterialBlendMode::Disabled, None, true),
            additive: material(MaterialBlendMode::AddHalf, None, true),
            // The two quads of a rail segment have opposite windings; back
            // faces cull so each side shows one quad.
            rail: material(MaterialBlendMode::Disabled, Some(rail_texture), true),
            sight,
            beams,
            score,
            score_box,
            frame,
            pause,
        })
    }
}
