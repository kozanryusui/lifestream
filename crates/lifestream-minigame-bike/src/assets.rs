//! Loads the bike course data, models, animations and textures.
//!
//! The scene loads everything from `ff7/data/minigame/high` when it starts and
//! drops it when it ends. Geometry stays in Bevy mesh-local axes, native
//! `(x, -y, -z)`, at native world units.

use crate::tables::{
    FLOOR_TEXTURES, G_BIKE_HUD_TEXTURES, MODELS, SKELETONS, STORY_HUD_TEXTURES, WALL_TEXTURES,
};
use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores, MeshPart},
    texture::{blend, image_from_tex},
    ModelLightingMode, ModelMaterial,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    minigame::bike::{BikeData, BikeMode},
    MaterialBlendMode, TEX,
};
use log::warn;

pub(crate) use lifestream_render::model::archive::SkeletonModel;
use lifestream_vfs::VFS;
use std::{collections::BTreeMap, sync::Arc};

/// Archive directory of the bike members.
const DIRECTORY: &str = "ff7/data/minigame/high";

/// Animation target namespace of the bike models.
pub(crate) const NAMESPACE: &str = "bike";

/// View depths where road and model colors start to darken and reach black.
const DEPTH_FADE: Vec2 = Vec2::new(3000.0, 6000.0);

/// Model ids that draw with additive blending regardless of their material:
/// the vehicle lights and shadow, an enemy part, the bike sparks and the hit
/// sparks.
const ADDITIVE_MODELS: [usize; 10] = [0x94, 0x95, 0x96, 0x97, 0x99, 0x9a, 0x9b, 0xaa, 0xab, 0xac];

/// Model ids of the backdrop layers in layer order.
const BACKDROP_MODELS: [usize; 4] = [0xae, 0xa5, 0xa3, 0xa7];

/// Vertex scale of the rigid models that are not backdrop layers.
const MODEL_SCALE: f32 = 2.0;

/// Vertex scale of the backdrop layers.
const BACKDROP_SCALE: f32 = 9.0;

/// Holds the loaded bike assets.
#[derive(Resource)]
pub(crate) struct BikeAssets {
    /// Course tables.
    pub data: BikeData,
    /// Rigid models indexed by model id; `None` for models that fail to load.
    /// Their colors darken with view depth.
    pub models: Vec<Option<Arc<RigidModel>>>,
    /// Backdrop layers `bgfar`, `bgfar2`, `bgfar3` and the sky, without depth fade.
    pub backdrop: Vec<Option<Arc<RigidModel>>>,
    /// Animated models indexed by skeleton instance.
    pub skeletons: Vec<Arc<SkeletonModel>>,
    /// Road floor materials indexed by road style.
    pub floors: Vec<Handle<ModelMaterial>>,
    /// Road wall materials indexed by wall texture index.
    pub walls: Vec<Handle<ModelMaterial>>,
    /// HUD textures of the selected course with their sizes in texels.
    pub hud: Vec<(Handle<Image>, Vec2)>,
}

/// Asset stores that bike loading fills.
pub(crate) type AssetStores<'w> = ArchiveStores<'w>;

/// Holds the meshes of a rigid model.
pub(crate) struct RigidModel {
    /// Meshes with their materials.
    pub parts: Vec<MeshPart>,
}

impl BikeAssets {
    /// Loads every asset of a course.
    pub(crate) fn load(vfs: &VFS, mode: &BikeMode, stores: &mut AssetStores<'_>) -> Result<Self> {
        let mut textures = ArchiveLoader::new(vfs, DIRECTORY);
        let data = BikeData::parse(&textures.bytes("aaaa.adr")?, &textures.bytes("baaa.bin")?)?;
        let mut by_name: BTreeMap<&str, Arc<RigidModel>> = BTreeMap::new();
        let mut models = Vec::with_capacity(MODELS.len());
        for (id, name) in MODELS.iter().enumerate() {
            if let Some(model) = by_name.get(name) {
                models.push(Some(model.clone()));
                continue;
            }
            let look = RigidLook {
                fade: true,
                additive: ADDITIVE_MODELS.contains(&id),
                scale: MODEL_SCALE,
            };
            match load_rigid(name, &look, &mut textures, stores) {
                Ok(model) => {
                    let model = Arc::new(model);
                    by_name.insert(name, model.clone());
                    models.push(Some(model));
                }
                Err(error) => {
                    warn!("Bike model {name} does not load: {error:#}");
                    models.push(None);
                }
            }
        }
        let backdrop = BACKDROP_MODELS
            .iter()
            .map(|id| {
                let name = MODELS.get(*id)?;
                let look = RigidLook {
                    fade: false,
                    additive: false,
                    scale: BACKDROP_SCALE,
                };
                load_rigid(name, &look, &mut textures, stores)
                    .map_err(|error| warn!("Bike backdrop {name} does not load: {error:#}"))
                    .ok()
                    .map(Arc::new)
            })
            .collect();
        let mut skeleton_cache: BTreeMap<&str, Arc<SkeletonModel>> = BTreeMap::new();
        let mut skeletons = Vec::with_capacity(SKELETONS.len());
        for descriptor in &SKELETONS {
            let model = match skeleton_cache.get(descriptor.skeleton) {
                Some(model) => model.clone(),
                None => {
                    let clips: Vec<String> = descriptor
                        .clips
                        .iter()
                        .map(|clip| format!("{clip}.a"))
                        .collect();
                    let clips: Vec<&str> = clips.iter().map(String::as_str).collect();
                    let model = Arc::new(
                        textures
                            .skeleton(
                                &format!("{}.hrc", descriptor.skeleton),
                                &clips,
                                NAMESPACE,
                                stores,
                            )
                            .with_context(|| format!("skeleton {}", descriptor.skeleton))?,
                    );
                    skeleton_cache.insert(descriptor.skeleton, model.clone());
                    model
                }
            };
            skeletons.push(model);
        }
        let road_material =
            |name: &str, stores: &mut AssetStores<'_>, textures: &mut ArchiveLoader| {
                let image = textures.texture(&format!("{name}.tex"), &mut stores.images)?;
                let mut material = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, Some(image));
                material.set_lighting_mode(ModelLightingMode::Unlit);
                material.uniform.depth_fade = DEPTH_FADE;
                Ok::<_, anyhow::Error>(stores.materials.add(material))
            };
        let floors = FLOOR_TEXTURES
            .iter()
            .map(|name| road_material(name, stores, &mut textures))
            .collect::<Result<_>>()?;
        let walls = WALL_TEXTURES
            .iter()
            .map(|name| road_material(name, stores, &mut textures))
            .collect::<Result<_>>()?;
        let hud_names: &[&str] = match mode {
            BikeMode::Story => &STORY_HUD_TEXTURES,
            BikeMode::GBike => &G_BIKE_HUD_TEXTURES,
        };
        let hud = hud_names
            .iter()
            .map(|name| {
                let tex: TEX = textures.parsed(&format!("{name}.tex"))?;
                let size = Vec2::new(tex.width as f32, tex.height as f32);
                Ok((stores.images.add(image_from_tex(&tex)?), size))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            data,
            models,
            backdrop,
            skeletons,
            floors,
            walls,
            hud,
        })
    }
}

/// Selects how a rigid model draws.
struct RigidLook {
    /// Darkens the model with view depth.
    fade: bool,
    /// Replaces the material blending with additive blending at half alpha.
    additive: bool,
    /// Vertex position multiplier.
    scale: f32,
}

/// Loads a rigid model by RSD stem.
fn load_rigid(
    name: &str,
    look: &RigidLook,
    textures: &mut ArchiveLoader,
    stores: &mut AssetStores<'_>,
) -> Result<RigidModel> {
    let mut parts = textures.resource_parts(name, 0, look.scale)?;
    for part in &mut parts {
        if look.fade {
            part.material.uniform.depth_fade = DEPTH_FADE;
        }
        if look.additive {
            if let Some((mode, alpha, _)) = blend(&MaterialBlendMode::AddHalf) {
                part.material.set_alpha_mode(mode);
                part.material.set_alpha(alpha);
            }
        }
    }
    Ok(RigidModel {
        parts: textures.register(parts, stores)?,
    })
}
