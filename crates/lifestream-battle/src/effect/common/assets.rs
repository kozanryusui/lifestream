//! Loads common impact and actor-flash atlases and sprite geometry.
//!
//! Preparation checks archive dependencies before scene ownership changes.
//! Registration attaches geometry and material handles to the battle scene root.
//! Presentation playback borrows those handles through the scene's lifetime.

use super::impacts::{self, ImpactCatalog};
use crate::{
    catalog::BATTLE_SCALE,
    effect::{
        asset::{sprite::prepare_single_texture, table},
        recipe::SpriteAssetId,
        runtime::invocation::{Effect, EffectBindings},
        schema::EffectDefinition,
        sprite::{SpriteFrame, SpriteFramePart},
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{texture::image_from_tex_palette, ModelLightingMode, ModelMaterial};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use lifestream_formats::{battle::SpriteTable, TEX};
use log::warn;
use std::collections::BTreeMap;
use std::mem;
use std::sync::Arc;

/// Holds common sprite assets until formation acceptance registers them.
pub(crate) struct PreparedSprites {
    /// Definition-owned common impact definitions retained until scene registration.
    impacts: Vec<EffectDefinition>,
    /// Impact atlas images indexed by the timetable's palette row.
    textures: BTreeMap<u8, Image>,
    /// Sprite meshes indexed by resource C01 through C08, then source group.
    sprites: [Vec<Mesh>; 8],
    /// Common actor-flash atlas decoded with its packed selector's palette row.
    flash_texture: Image,
    /// Eight actor-flash meshes in 15 Hz frame order, in Bevy camera-local battle units.
    flash_frames: Vec<Mesh>,
}

/// Retains the common actor-flash sequence throughout a battle scene.
///
/// [`register`] stores the handles on the scene root. Actor flash emitters borrow
/// them until their scope or the scene retires.
#[derive(Component)]
pub(crate) struct FlashAssets {
    /// Scene-owned additive, unlit atlas material for actor-flash palette selection.
    pub material: Handle<ModelMaterial>,
    /// Scene-owned eight-frame strip in source age order.
    pub frames: Vec<Handle<Mesh>>,
}

/// Retains common impact geometry and material throughout a battle scene.
///
/// [`register`] stores the handles on the scene root. Impact timelines borrow
/// them until their scope or the scene retires.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component)]
pub(crate) struct ImpactAssets {
    /// Scene-owned additive, unlit frames keyed by sprite bank and timetable palette row.
    pub bindings: Arc<EffectBindings>,
}

/// Loads impact banks and the actor-flash strip before battle acceptance.
///
/// Logical sprite dependencies resolve to their named resource directory or
/// archive root. Absent or ambiguous members fail preparation. Group geometry
/// uses Bevy local battle units and normalized texture coordinates.
pub(crate) fn prepare(vfs: &VFS) -> Result<PreparedSprites> {
    let texture: TEX = vfs.get_parsed("ff7/data/battle/seffect3.tex")?;
    let size = Vec2::new(texture.width as f32, texture.height as f32);
    let mut sprites = Vec::new();
    for index in 1..=8 {
        let named = format!("ff7/data/battle/effect/hitmark/jo_c{index:02}.s");
        let root = format!("ff7/data/battle/jo_c{index:02}.s");
        let named_exists = vfs.file_exists(&named);
        let root_exists = vfs.file_exists(&root);
        ensure!(
            named_exists != root_exists,
            "impact resource C{index:02} is absent or ambiguous"
        );
        let path = if named_exists { named } else { root };
        let table: SpriteTable = vfs.get_parsed(&path)?;
        sprites.push(
            prepare_single_texture(&table::sprite_groups(&table), size)
                .with_context(|| format!("impact geometry {path}"))?,
        );
    }
    let flash: TEX = vfs.get_parsed("ff7/data/battle/seffect1.tex")?;
    ensure!(
        flash.width >= 256 && flash.height >= 191,
        "actor-flash strip exceeds its atlas"
    );
    let palette = usize::try_from((0x7a07u32 >> 6).saturating_sub(flash.palette_origin_y))?;
    let flash_texture = image_from_tex_palette(&flash, palette)?;
    let mut flash_frames = Vec::new();
    for age in 0..8 {
        // Template origin(-16,-32) and dimensions31 use eight native units per source pixel.
        let x = -16.0 * 8.0 * BATTLE_SCALE;
        let top = 32.0 * 8.0 * BATTLE_SCALE;
        let right = x + 31.0 * 8.0 * BATTLE_SCALE;
        let bottom = top - 31.0 * 8.0 * BATTLE_SCALE;
        let u = (age as f32 * 32.0 + 0.5) / flash.width as f32;
        let v = 160.5 / flash.height as f32;
        // The direct quad's UV span is dimensions-1, independently of its geometry dimensions.
        let u_end = u + 30.0 / flash.width as f32;
        let v_end = v + 30.0 / flash.height as f32;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [x, top, 0.0],
                [x, bottom, 0.0],
                [right, top, 0.0],
                [right, top, 0.0],
                [x, bottom, 0.0],
                [right, bottom, 0.0],
            ],
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![
                [u, v],
                [u, v_end],
                [u_end, v],
                [u_end, v],
                [u, v_end],
                [u_end, v_end],
            ],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 6]);
        flash_frames.push(mesh);
    }
    let impact_definitions = impacts::prepare(&sprites)?;
    Ok(PreparedSprites {
        impacts: impact_definitions,
        flash_texture,
        flash_frames,
        textures: (19..=26)
            .map(|palette| {
                // Timetable payloads select atlas palette rows 19 through 26.
                Ok((
                    palette,
                    image_from_tex_palette(&texture, usize::from(palette))?,
                ))
            })
            .collect::<Result<_>>()?,
        sprites: sprites
            .try_into()
            .map_err(|_| anyhow!("impact sprite resource count differs from eight"))?,
    })
}

/// Registers common sprite assets on the scene root during scene construction in [`Last`].
///
/// The root owns all registered frames and the atlas-bearing material until teardown.
pub(crate) fn register(
    In((root, mut prepared)): In<(Entity, PreparedSprites)>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let palette_materials: BTreeMap<u8, Handle<ModelMaterial>> = mem::take(&mut prepared.textures)
        .into_iter()
        .map(|(palette, image)| {
            let texture = images.add(image);
            // The host blend adds source and destination; unlit colors retain full intensity.
            let mut material = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, Some(texture));
            material.set_lighting_mode(ModelLightingMode::Unlit);
            (palette, materials.add(material))
        })
        .collect();
    let sprites: [Vec<Handle<Mesh>>; 8] = mem::take(&mut prepared.sprites)
        .map(|frames| frames.into_iter().map(|frame| meshes.add(frame)).collect());
    let mut bindings = BTreeMap::new();
    for (bank, frames) in sprites.iter().enumerate() {
        for (palette, material) in &palette_materials {
            bindings.insert(
                (SpriteAssetId(bank), *palette),
                Arc::from(
                    frames
                        .iter()
                        .map(|mesh| SpriteFrame {
                            parts: vec![SpriteFramePart {
                                mesh: mesh.clone(),
                                material: material.clone(),
                            }],
                        })
                        .collect::<Vec<_>>(),
                ),
            );
        }
    }
    let flash_texture = images.add(mem::take(&mut prepared.flash_texture));
    let mut flash_material = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, Some(flash_texture));
    flash_material.set_lighting_mode(ModelLightingMode::Unlit);
    let flashes = FlashAssets {
        material: materials.add(flash_material),
        frames: mem::take(&mut prepared.flash_frames)
            .into_iter()
            .map(|frame| meshes.add(frame))
            .collect(),
    };
    let bindings = Arc::new(EffectBindings {
        joints: BTreeMap::new(),
        textures: BTreeMap::new(),
        models: BTreeMap::new(),
        frames: bindings,
        meshes: BTreeMap::new(),
    });
    let entries = mem::take(&mut prepared.impacts)
        .into_iter()
        .map(|definition| Effect::new(Arc::new(definition), bindings.clone()))
        .collect::<Result<Vec<_>>>();
    let entries = match entries {
        Ok(entries) => entries,
        Err(error) => {
            warn!("Common impact registration aborted: {error:#}");
            return;
        }
    };
    commands.entity(root).insert((
        ImpactCatalog { entries },
        ImpactAssets { bindings },
        flashes,
    ));
}
