//! Loads sprite sources and constructs their display order.
//!
//! Script declarations supply table paths or atlas rectangles with texture bindings.
//! Appended tables extend a bank with further groups, each with its own palette row.
//! Registration owns unlit materials with the declared blend equation and
//! geometry. Display sequences
//! retain asset handles through effect tails, including repeated source groups.

use super::{
    super::table::{self, SpriteQuad},
    PaletteCycle, SpriteFrames, SpriteSource, SpriteTableSource, SpriteTextures,
};
use crate::effect::{
    asset::blend::EffectBlend,
    asset::sprite::{
        prepare_single_texture, prepare_texture_pages, SpriteFrameMeshes, SpriteMeshPart,
        SpriteTextureId, TexturePageBinding,
    },
    recipe::SpriteAssetId,
    sprite::{SpriteFrame, SpriteFramePart},
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    texture::{image_from_tex_colors, image_from_tex_palette},
    ModelDepth, ModelMaterial,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{battle::SpriteTable, common::image::Color, TEX};
use std::{collections::BTreeMap, sync::Arc};

/// Retains sprite geometry and display order until runtime registration.
pub(crate) struct SpriteBank {
    /// Definition-owned bank identity, unique within the entry's sprite bindings.
    pub(crate) asset: SpriteAssetId,
    /// Script-owned texture palette row retained in runtime binding keys.
    pub(crate) palette: u8,
    /// Script-owned blend of every frame.
    blend: EffectBlend,
    /// Script-owned depth policy of every frame.
    depth: ModelDepth,
    /// Loader-owned source groups and consecutive texture runs.
    frames: Vec<SpriteFrameMeshes>,
    /// Loader-owned selected-palette images indexed by texture identity.
    images: Vec<Image>,
    /// Definition-owned group indices in 15 Hz display order, bounded to 1..=4096.
    display: Vec<usize>,
}

/// Loads texture-bound geometry and checks every display group.
///
/// A palette cycle returns a bank per cycle key; other sources return a single bank.
pub(crate) fn load(vfs: &VFS, source: &SpriteSource) -> Result<Vec<SpriteBank>> {
    let Some(cycle) = &source.cycle else {
        return Ok(vec![load_bank(vfs, source, None)?]);
    };
    ensure!(
        cycle.count > 0
            && matches!(
                source.frames,
                SpriteFrames::Range { .. } | SpriteFrames::Indices(_)
            ),
        "sprite palette cycle requires keys and a single table"
    );
    (0..cycle.count)
        .map(|step| load_bank(vfs, source, Some((cycle, step))))
        .collect()
}

/// Decodes a palette row, optionally rotated by a palette cycle step.
fn decode(texture: &TEX, palette: u8, rotation: Option<(&PaletteCycle, u8)>) -> Result<Image> {
    let Some((cycle, step)) = rotation else {
        return image_from_tex_palette(texture, usize::from(palette));
    };
    let base = texture
        .palette(usize::from(palette))
        .with_context(|| format!("sprite cycle palette row {palette} is absent"))?;
    let first = usize::from(cycle.first);
    let count = usize::from(cycle.count);
    let step = usize::from(step);
    ensure!(
        count > 0 && first + count <= base.len(),
        "sprite palette cycle exceeds its palette row"
    );
    let mut colors = base.to_vec();
    for (offset, color) in colors.iter_mut().skip(first).take(count).enumerate() {
        *color = *base
            .get(first + (offset + count - step % count) % count)
            .context("sprite palette cycle entry is absent")?;
    }
    for entry in cycle.cleared {
        *colors
            .get_mut(usize::from(*entry))
            .context("sprite palette cycle cleared entry is absent")? = Color::default();
    }
    image_from_tex_colors(texture, &colors)
}

/// Loads a bank whose images decode the source row or a cycle key.
fn load_bank(
    vfs: &VFS,
    source: &SpriteSource,
    rotation: Option<(&PaletteCycle, u8)>,
) -> Result<SpriteBank> {
    let appended = match &source.frames {
        SpriteFrames::Appended(tables) => *tables,
        SpriteFrames::Range { .. } | SpriteFrames::Indices(_) => &[],
    };
    // Each table binds its own palette images of the declared textures.
    let read = |source: &SpriteTableSource| -> Result<Vec<Vec<SpriteQuad>>> {
        match source {
            SpriteTableSource::File(path) => {
                Ok(table::sprite_groups(&vfs.get_parsed::<SpriteTable>(path)?))
            }
            SpriteTableSource::Table(groups) => {
                Ok(groups.iter().map(|group| group.to_vec()).collect())
            }
        }
    };
    let mut tables: Vec<(Vec<Vec<SpriteQuad>>, u8)> = vec![(read(&source.table)?, source.palette)];
    for (table, palette) in appended {
        tables.push((read(table)?, *palette));
    }
    let mut images = Vec::new();
    let mut frames: Vec<SpriteFrameMeshes> = Vec::new();
    match &source.textures {
        SpriteTextures::Single(path) => {
            let texture: TEX = vfs.get_parsed(path)?;
            let size = Vec2::new(texture.width as f32, texture.height as f32);
            for (table, palette) in tables {
                let texture_id = SpriteTextureId(images.len());
                images.push(decode(&texture, palette, rotation)?);
                frames.extend(
                    prepare_single_texture(&table, size)?
                        .into_iter()
                        .map(|mesh| SpriteFrameMeshes {
                            parts: vec![SpriteMeshPart {
                                texture: texture_id.clone(),
                                mesh,
                            }],
                        }),
                );
            }
        }
        SpriteTextures::Pages(paths) => {
            let mut textures = Vec::new();
            for (page, path) in *paths {
                let texture: TEX = vfs.get_parsed(path)?;
                textures.push((*page, texture));
            }
            for (table, palette) in tables {
                let mut pages = BTreeMap::new();
                for (page, texture) in &textures {
                    pages.insert(
                        *page,
                        TexturePageBinding {
                            texture: SpriteTextureId(images.len()),
                            dimensions: Vec2::new(texture.width as f32, texture.height as f32),
                        },
                    );
                    images.push(decode(texture, palette, rotation)?);
                }
                frames.extend(prepare_texture_pages(&table, &pages)?);
            }
        }
    }
    let display: Vec<usize> = match &source.frames {
        SpriteFrames::Range { start, end } => {
            ensure!(
                end > start && end - start <= 4096,
                "sprite frame range requires 1..=4096 groups"
            );
            (*start..*end).collect()
        }
        SpriteFrames::Indices(indices) => indices.to_vec(),
        SpriteFrames::Appended(_) => (0..frames.len()).collect(),
    };
    ensure!(
        !display.is_empty() && display.len() <= 4096,
        "indexed sprite display requires 1..=4096 frames"
    );
    ensure!(
        display.iter().all(|index| *index < frames.len()),
        "indexed sprite display group is absent"
    );
    Ok(SpriteBank {
        asset: source.asset,
        palette: rotation.map_or(source.palette, |(_, step)| step),
        blend: source.blend,
        depth: source.depth,
        frames,
        images,
        display,
    })
}

impl SpriteBank {
    /// Registers source geometry and retains handles in display order.
    pub(crate) fn register(
        self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ModelMaterial>,
    ) -> Result<Arc<[SpriteFrame]>> {
        let materials: Vec<_> = self
            .images
            .into_iter()
            .map(|image| {
                let texture = images.add(image);
                materials.add(self.blend.material(Some(texture), &self.depth))
            })
            .collect();
        let mut frames = Vec::new();
        for frame in self.frames {
            let mut parts = Vec::new();
            for part in frame.parts {
                let material = materials
                    .get(part.texture.0)
                    .context("indexed sprite texture binding is absent")?;
                parts.push(SpriteFramePart {
                    mesh: meshes.add(part.mesh),
                    material: material.clone(),
                });
            }
            frames.push(SpriteFrame { parts });
        }
        self.display
            .into_iter()
            .map(|index| {
                let frame = frames
                    .get(index)
                    .context("indexed sprite display group is absent")?;
                Ok(SpriteFrame {
                    parts: frame
                        .parts
                        .iter()
                        .map(|part| SpriteFramePart {
                            mesh: part.mesh.clone(),
                            material: part.material.clone(),
                        })
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>>>()
            .map(Arc::from)
    }
}
