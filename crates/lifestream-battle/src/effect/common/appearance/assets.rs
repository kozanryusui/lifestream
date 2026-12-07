//! Loads the mesh bundle and palette-bound sprite used by common appearances.
//!
//! Preparation owns CPU assets until scene acceptance. Registration consumes
//! them into asset handles and retains definitions and bindings on the scene
//! root. Visual births borrow that catalog until scope or scene teardown.

use super::{definitions, AppearanceEntry, AppearanceKind};
use crate::effect::{
    asset::{
        blend::{EffectBlend, MeshBlend},
        mesh::{self, MeshAssets, MeshMaterialPolicy},
        sprite::prepare_single_texture,
        table,
    },
    recipe::{MeshAssetId, SpriteAssetId},
    runtime::invocation::{Effect, EffectBindings},
    sprite::{SpriteFrame, SpriteFramePart},
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    texture::image_from_tex_palette, ModelDepth, ModelLightingMode, ModelMaterial,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{battle::SpriteTable, TEX};
use log::error;
use std::{collections::BTreeMap, mem, sync::Arc};

/// Holds appearance assets until scene registration consumes them.
pub(crate) struct PreparedAppearance {
    /// Preparation-owned definitions in semantic style order.
    entries: Vec<AppearanceEntry>,
    /// Preparation-owned descriptor meshes indexed JO_P01 through JO_P03.
    meshes: Vec<MeshAssets>,
    /// Preparation-owned group-zero sprite geometry in camera-plane world units.
    sprite: Option<Mesh>,
    /// Preparation-owned atlas images indexed by zero-based palette row.
    textures: BTreeMap<u8, Image>,
}

/// Retains appearance definitions and assets throughout the battle scene.
///
/// [`register`] inserts this on the scene root. Actor requests select its entries;
/// invocations borrow its bindings through their visual tails.
#[derive(Component)]
pub(crate) struct AppearanceCatalog {
    /// Scene-owned definitions selected by the acting actor's requested style.
    pub entries: Vec<(AppearanceKind, Effect)>,
}

/// Prepares additive mesh geometry and palette variants before scene acceptance.
pub(crate) fn prepare(vfs: &VFS) -> Result<PreparedAppearance> {
    let mut meshes = Vec::new();
    for (index, descriptor) in [
        "ff7/data/battle/magic/limit/jo_p01.rsd",
        "ff7/data/battle/magic/limit/jo_p02.rsd",
        "ff7/data/battle/jo_p03.rsd",
    ]
    .into_iter()
    .enumerate()
    {
        // Descriptor multiplier 0x0019 scales native geometry before battle-to-world conversion.
        meshes.push(mesh::load(
            vfs,
            descriptor,
            "ff7/data/battle",
            "ff7/data/battle",
            25.0,
            None,
            MeshMaterialPolicy {
                blend: MeshBlend::Fixed(EffectBlend::Additive),
                depth: ModelDepth::Automatic,
                // Request 0x0080 selects palette row 2; vanilla JO_B04 falls back to row zero.
                palette: if index == 2 { 2 } else { 0 },
                cull: false,
            },
        )?);
    }
    let atlas: TEX = vfs.get_parsed("ff7/data/battle/seffect1.tex")?;
    let table: SpriteTable = vfs.get_parsed("ff7/data/battle/summon.s")?;
    let mut groups = table::sprite_groups(&table);
    ensure!(
        groups.first().is_some_and(|group| !group.is_empty()),
        "appearance sprite group zero is absent"
    );
    groups.truncate(1);
    let sprite =
        prepare_single_texture(&groups, Vec2::new(atlas.width as f32, atlas.height as f32))?
            .into_iter()
            .next()
            .context("appearance sprite geometry is absent")?;
    let textures = definitions::PALETTES
        .iter()
        .map(|palette| {
            // Palette override words select rows after shifting by six; atlas origin is not subtracted.
            Ok((
                *palette,
                image_from_tex_palette(&atlas, usize::from(*palette))?,
            ))
        })
        .collect::<Result<_>>()?;
    Ok(PreparedAppearance {
        entries: definitions::prepare()?,
        meshes,
        sprite: Some(sprite),
        textures,
    })
}

/// Registers appearance handles on the scene root during scene construction in [`Last`].
///
/// Absent geometry logs an error and cancels registration.
pub(crate) fn register(
    In((root, mut prepared)): In<(Entity, PreparedAppearance)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let Some(sprite) = prepared.sprite.take() else {
        error!("Battle appearance registration aborted: sprite geometry is absent");
        return;
    };
    let sprite = meshes.add(sprite);
    let mesh_bindings = mem::take(&mut prepared.meshes)
        .into_iter()
        .enumerate()
        .map(|(index, mesh)| (MeshAssetId(index), mesh.register(&mut meshes, &mut images)))
        .collect();
    let frames = mem::take(&mut prepared.textures)
        .into_iter()
        .map(|(palette, image)| {
            let texture = images.add(image);
            let mut material = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, Some(texture));
            material.set_lighting_mode(ModelLightingMode::Unlit);
            let material = materials.add(material);
            let frames: Arc<[SpriteFrame]> = (0..8)
                .map(|_| SpriteFrame {
                    parts: vec![SpriteFramePart {
                        mesh: sprite.clone(),
                        material: material.clone(),
                    }],
                })
                .collect::<Vec<_>>()
                .into();
            ((SpriteAssetId(0), palette), frames)
        })
        .collect();
    let bindings = Arc::new(EffectBindings {
        joints: BTreeMap::new(),
        textures: BTreeMap::new(),
        models: BTreeMap::new(),
        meshes: mesh_bindings,
        frames,
    });
    let entries = mem::take(&mut prepared.entries)
        .into_iter()
        .map(|entry| {
            Ok((
                entry.kind,
                Effect::new(Arc::new(entry.definition), bindings.clone())?,
            ))
        })
        .collect::<Result<Vec<_>>>();
    match entries {
        Ok(entries) => {
            commands.entity(root).insert(AppearanceCatalog { entries });
        }
        Err(error) => error!("Battle appearance registration aborted: {error:#}"),
    }
}
