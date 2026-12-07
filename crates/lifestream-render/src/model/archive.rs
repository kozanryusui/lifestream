//! Loads field-format models from a minigame archive directory.
//!
//! Minigame archives store skeletons (`.hrc`), resource descriptors
//! (`.rsd`), polygons (`.p`), animations (`.a`) and textures (`.tex`) in the
//! field model formats under flat member names. The loaders here resolve
//! members by name in one directory and add the meshes, materials, clips and
//! images to the Bevy asset stores. Geometry stays in Bevy mesh-local axes,
//! native `(x, -y, -z)`.

use super::{
    animation::{self, ClipEnd},
    part::{resource_filename, rigid_parts, RigidPart},
    skeleton::Skeleton,
    texture::image_from_tex,
    ModelMaterial,
};

use anyhow::Result;
use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_formats::{A, HRC, P, RSD, TEX};
use lifestream_vfs::VFS;
use std::collections::BTreeMap;

/// Mutable asset stores that archive loading fills.
#[derive(SystemParam)]
pub struct ArchiveStores<'w> {
    /// Image store that archive textures load into.
    pub images: ResMut<'w, Assets<Image>>,
    /// Mesh store that archive part meshes load into.
    pub meshes: ResMut<'w, Assets<Mesh>>,
    /// Model materials.
    pub materials: ResMut<'w, Assets<ModelMaterial>>,
    /// Animation clips.
    pub clips: ResMut<'w, Assets<AnimationClip>>,
    /// Animation graphs.
    pub graphs: ResMut<'w, Assets<AnimationGraph>>,
}

/// Holds a mesh with its material and the joint that carries it.
pub struct MeshPart {
    /// Joint index; `0` for rigid models.
    pub joint: usize,
    /// Mesh in Bevy mesh-local axes.
    pub mesh: Handle<Mesh>,
    /// Model material of the mesh, with culling on and the part texture.
    pub material: Handle<ModelMaterial>,
}

/// Holds the skeleton, meshes and clips of an animated model.
pub struct SkeletonModel {
    /// Joint hierarchy in Bevy mesh-local axes.
    pub skeleton: Skeleton,
    /// Meshes attached to joints.
    pub parts: Vec<MeshPart>,
    /// Animation graph with a node per clip.
    pub graph: Handle<AnimationGraph>,
    /// Graph nodes in clip order.
    pub nodes: Vec<AnimationNodeIndex>,
    /// Pose counts in clip order.
    pub frames: Vec<usize>,
}

/// Loads archive members of a directory and caches their textures by name.
pub struct ArchiveLoader<'a> {
    /// Virtual file system.
    vfs: &'a VFS,
    /// Archive directory, such as `ff7/data/minigame/chocobo`.
    directory: &'a str,
    /// Image handles by `.tex` member name.
    images: BTreeMap<String, Handle<Image>>,
}

impl<'a> ArchiveLoader<'a> {
    /// Creates a loader for the members of `directory`.
    pub fn new(vfs: &'a VFS, directory: &'a str) -> Self {
        Self {
            vfs,
            directory,
            images: BTreeMap::new(),
        }
    }

    /// Returns the bytes of a member.
    pub fn bytes(&self, member: &str) -> Result<Vec<u8>> {
        self.vfs.get(format!("{}/{member}", self.directory))
    }

    /// Returns a parsed member.
    pub fn parsed<T: lifestream_formats::Parsable>(&self, member: &str) -> Result<T> {
        self.vfs.get_parsed(format!("{}/{member}", self.directory))
    }

    /// Returns the image of a texture member, loading it on first use.
    pub fn texture(&mut self, member: &str, images: &mut Assets<Image>) -> Result<Handle<Image>> {
        if let Some(image) = self.images.get(member) {
            return Ok(image.clone());
        }
        let tex: TEX = self.parsed(member)?;
        let image = images.add(image_from_tex(&tex)?);
        self.images.insert(member.to_string(), image.clone());
        Ok(image)
    }

    /// Loads the polygon parts of an RSD resource with vertex positions
    /// multiplied by `scale`, attached to `joint`.
    pub fn resource_parts(
        &self,
        reference: &str,
        joint: usize,
        scale: f32,
    ) -> Result<Vec<RigidPart>> {
        let descriptor: RSD = self.parsed(&resource_filename(reference, "rsd"))?;
        let polygon: P = self.parsed(&resource_filename(&descriptor.ply, "p"))?;
        rigid_parts(&polygon, &descriptor, joint, scale)
    }

    /// Adds the meshes and materials of rigid parts to the stores.
    ///
    /// The model faces cull their back sides.
    pub fn register(
        &mut self,
        parts: Vec<RigidPart>,
        stores: &mut ArchiveStores<'_>,
    ) -> Result<Vec<MeshPart>> {
        let mut handles = Vec::with_capacity(parts.len());
        for mut part in parts {
            if let Some(name) = &part.texture {
                let image = self.texture(name, &mut stores.images)?;
                part.material.set_texture(Some(image));
            }
            part.material.cull = true;
            handles.push(MeshPart {
                joint: part.joint,
                mesh: stores.meshes.add(part.mesh),
                material: stores.materials.add(part.material),
            });
        }
        Ok(handles)
    }

    /// Loads an animated model from a skeleton member and animation members.
    ///
    /// `namespace` names the animation targets; models that share an
    /// animation player hierarchy must share it.
    pub fn skeleton(
        &mut self,
        skeleton: &str,
        clips: &[&str],
        namespace: &str,
        stores: &mut ArchiveStores<'_>,
    ) -> Result<SkeletonModel> {
        let source: HRC = self.parsed(skeleton)?;
        let prepared = Skeleton::prepare(&source, 1.0)?;
        let mut parts = Vec::new();
        for (index, joint) in source.joints.iter().enumerate() {
            for reference in &joint.rsds {
                parts.extend(self.resource_parts(reference, index, 1.0)?);
            }
        }
        let parts = self.register(parts, stores)?;
        let mut graph = AnimationGraph::new();
        let mut nodes = Vec::with_capacity(clips.len());
        let mut frames = Vec::with_capacity(clips.len());
        for name in clips {
            let clip: A = self.parsed(name)?;
            frames.push(clip.frames.len());
            let converted = animation::convert(&clip, 1.0, namespace, ClipEnd::LoopClosure)?;
            nodes.push(graph.add_clip(stores.clips.add(converted), 1.0, graph.root));
        }
        Ok(SkeletonModel {
            skeleton: prepared,
            parts,
            graph: stores.graphs.add(graph),
            nodes,
            frames,
        })
    }
}
