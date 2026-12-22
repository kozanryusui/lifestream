//! Loads world model geometry, textures, and clips into Bevy assets.
//!
//! Model source names determine aliases. The returned catalog retains shared
//! handles for those aliases and both Highwind appearances.

use super::source;
use super::{ModelAssets, ModelCatalog, WorldModel};
use crate::catalog::models;
use lifestream_render::model::{
    animation::{self, ClipEnd},
    figure::{usual, Action, Figure},
    part::{resource_filename, rigid_parts, RigidPart},
    skeleton::Skeleton,
    texture::{blend, image_from_tex},
    ModelLightingMode, ModelMaterial,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::world::model_registry::CLOUD;
use lifestream_formats::{CharacterId, MaterialBlendMode, A, HRC, P, RSD, TEX};
use lifestream_vfs::VFS;
use std::{collections::BTreeMap, sync::Arc};

/// Holds converted geometry and clips until their handles enter Bevy assets.
struct ModelDefinition {
    /// Joint parents and local offsets in Y-up model axes and native world units.
    skeleton: Skeleton,
    /// Rigid mesh attachments in skeleton-joint order.
    parts: Vec<RigidPart>,
    /// Clips in catalog order, with a closing loop sample.
    clips: Vec<AnimationClip>,
    /// Authored pose counts, excluding the closing sample.
    frames: Vec<usize>,
}

/// Loads each resolved model at boot.
pub(crate) fn load(
    vfs: &VFS,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    clips: &mut Assets<AnimationClip>,
    graphs: &mut Assets<AnimationGraph>,
) -> Result<ModelCatalog> {
    let mut definitions: BTreeMap<WorldModel, Arc<ModelAssets>> = BTreeMap::new();
    let mut image_handles = BTreeMap::new();
    let mut identities: BTreeMap<&str, WorldModel> = BTreeMap::new();
    for (id, resource) in models::RESOLVED_MODELS {
        if let Some(original) = identities.get(resource.name) {
            let assets = definitions
                .get(original)
                .context("missing model alias source")?
                .clone();
            definitions.insert(*id, assets);
            continue;
        }
        let sources = resource
            .animations
            .iter()
            .map(|name| vfs.get_parsed(format!("ff7/data/wm/{name}")))
            .collect::<Result<_>>()?;
        let definition = load_definition(
            vfs,
            &ModelSource {
                name: resource.name,
                directory: "wm",
                skeleton: resource.skeleton,
                scale: resource.world_scale(),
            },
            sources,
            images,
            &mut image_handles,
        )?;
        let assets = definition.into_assets(&image_handles, meshes, materials, clips, graphs)?;
        identities.insert(resource.name, *id);
        definitions.insert(*id, assets);
    }
    Ok(ModelCatalog {
        definitions,
        leaders: Vec::new(),
    })
}

/// Loads the figure of a leader for the Cloud actor of the world map.
///
/// The skeleton and meshes are those of the field model, which have the
/// proportions of the world models. The clips take the places of Cloud's
/// clips: his stand and run become the actions of the figure, the others
/// convert, so that a rider keeps the frame counts of the chocobo.
pub(crate) fn load_leader(
    vfs: &VFS,
    figure: &Figure,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    clips: &mut Assets<AnimationClip>,
    graphs: &mut Assets<AnimationGraph>,
) -> Result<Arc<ModelAssets>> {
    let cloud = usual(CharacterId::Cloud).context("missing figure of Cloud")?;
    let mut sources = Vec::new();
    for (index, name) in CLOUD.animations.iter().enumerate() {
        sources.push(match index {
            0 => figure.action(vfs, Action::Stand)?,
            1 => figure.action(vfs, Action::Run)?,
            _ => figure.convert(vfs, cloud, vfs.get_parsed(format!("ff7/data/wm/{name}"))?)?,
        });
    }
    let mut image_handles = BTreeMap::new();
    let definition = load_definition(
        vfs,
        &ModelSource {
            name: figure.skeleton,
            directory: "field",
            skeleton: &format!("{}.hrc", figure.skeleton),
            scale: CLOUD.world_scale(),
        },
        sources,
        images,
        &mut image_handles,
    )?;
    definition.into_assets(&image_handles, meshes, materials, clips, graphs)
}

/// Names the files of a model.
struct ModelSource<'a> {
    /// Name of the model in error messages; `barrier` has its own blending.
    name: &'a str,
    /// Data directory of the files.
    directory: &'a str,
    /// Skeleton file name.
    skeleton: &'a str,
    /// World units per model unit.
    scale: f32,
}

/// Converts a model's skeleton, attachments, and ordered clips.
fn load_definition(
    vfs: &VFS,
    resource: &ModelSource,
    sources: Vec<A>,
    images: &mut Assets<Image>,
    image_handles: &mut BTreeMap<String, Handle<Image>>,
) -> Result<ModelDefinition> {
    let skeleton: HRC = vfs.get_parsed(format!(
        "ff7/data/{}/{}",
        resource.directory, resource.skeleton
    ))?;
    let directory = resource.directory;
    let scale = resource.scale;
    let bones = Skeleton::prepare(&skeleton, scale)?;
    let mut parts = Vec::new();
    for (index, joint) in skeleton.joints.iter().enumerate() {
        for reference in &joint.rsds {
            let descriptor: RSD = vfs.get_parsed(format!(
                "ff7/data/{directory}/{}",
                resource_filename(reference, "rsd")
            ))?;
            let polygon: P = vfs.get_parsed(format!(
                "ff7/data/{directory}/{}",
                resource_filename(&descriptor.ply, "p")
            ))?;
            parts.extend(
                rigid_parts(&polygon, &descriptor, index, scale)
                    .with_context(|| format!("{} attachment {reference}", resource.name))?,
            );
        }
    }
    if resource.name == "barrier" {
        // The theme model loader requests blend mode 0 for the resource named
        // "barrier" and rewrites every material of it to that mode: alpha 0x80,
        // drawn in the pass that tests depth without writing it. Every other
        // world model keeps the opaque mode 4 of its `.p` materials.
        let (mode, alpha, depth_bias) =
            blend(&MaterialBlendMode::AlphaHalf).context("unsupported barrier blending")?;
        for part in &mut parts {
            let mut material = ModelMaterial::new(mode, alpha, depth_bias, None);
            material.set_lighting_mode(ModelLightingMode::Unlit);
            // World models keep back-face culling. Only the near shell of the
            // dome blends over the scene, so the shell order cannot darken half of it.
            material.cull = true;
            part.material = material;
        }
    }
    for part in &parts {
        if let Some(name) = &part.texture {
            if !image_handles.contains_key(name) {
                let texture: TEX = vfs.get_parsed(format!("ff7/data/{directory}/{name}"))?;
                image_handles.insert(name.clone(), images.add(image_from_tex(&texture)?));
            }
        }
    }
    let mut clips = Vec::new();
    let mut frames = Vec::new();
    for (index, clip) in sources.iter().enumerate() {
        source::check_animation(&skeleton, clip)
            .with_context(|| format!("{} clip {index}", resource.skeleton))?;
        frames.push(clip.frames.len());
        clips.push(animation::convert(
            clip,
            scale,
            "world",
            ClipEnd::LoopClosure,
        )?);
    }
    Ok(ModelDefinition {
        skeleton: bones,
        parts,
        clips,
        frames,
    })
}

impl ModelDefinition {
    /// Adds the geometry, materials, and clips to Bevy assets.
    fn into_assets(
        self,
        images: &BTreeMap<String, Handle<Image>>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ModelMaterial>,
        clips: &mut Assets<AnimationClip>,
        graphs: &mut Assets<AnimationGraph>,
    ) -> Result<Arc<ModelAssets>> {
        let mut parts = Vec::new();
        for mut part in self.parts {
            if let Some(name) = &part.texture {
                part.material.set_texture(Some(
                    images
                        .get(name)
                        .context("missing registered model texture")?
                        .clone(),
                ));
            }
            parts.push((
                part.joint,
                meshes.add(part.mesh),
                materials.add(part.material),
            ));
        }
        let mut graph = AnimationGraph::new();
        let nodes = self
            .clips
            .into_iter()
            .map(|clip| graph.add_clip(clips.add(clip), 1.0, graph.root))
            .collect();
        Ok(Arc::new(ModelAssets {
            skeleton: self.skeleton,
            parts,
            nodes,
            frames: self.frames,
            graph: graphs.add(graph),
        }))
    }
}
