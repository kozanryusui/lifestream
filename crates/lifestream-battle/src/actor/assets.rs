//! Registers actor packages as scene-owned model assets.
//!
//! Model instances share geometry and motion handles and clone visible materials.
//! Geometry and motion assets remain owned by the scene root until teardown,
//! including packages whose actor is hidden at startup.

use super::{
    animation::{self, AnimationAssets},
    model::{ActorMetadata, ActorModel, ActorPart},
    motion::ActorMotion,
    placement::ActorRole,
    weapon::PreparedWeapon,
};
use lifestream_render::model::{skeleton::Skeleton, texture::IndexedTexture, ModelMaterial};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Owns registered model packages for the accepted scene.
#[derive(Component)]
pub(crate) struct ActorModels {
    /// Packages indexed by the preparation model references, authoritative until teardown.
    pub models: Vec<ModelAssets>,
    /// Selected weapon geometry assets, authoritative until scene teardown.
    pub(crate) weapons: Vec<WeaponAssets>,
    /// Index of the Frog model in [`ActorModels::models`]; absent when it failed to load.
    pub frog: Option<usize>,
}

/// Owns visible material handles for an actor instance.
///
/// Scene construction creates these materials. Appearance systems can update
/// their uniforms throughout the actor's lifetime; teardown releases the handles.
#[derive(Component)]
pub(crate) struct ActorMaterials {
    /// Body then weapon material handles in source group order, owned by the actor placement.
    pub parts: Vec<Handle<ModelMaterial>>,
}

/// Supplies skeleton and render assets for instances of a package.
pub(crate) struct ModelAssets {
    /// Package kind used by model-preview facing rules throughout its lifetime.
    pub(super) role: ActorRole,
    /// Source-ordered skeleton in Bevy model-local battle units.
    pub(super) skeleton: Skeleton,
    /// Source joint polygon groups with scene-owned handles.
    pub(super) parts: Vec<ModelPart>,
    /// Package motion slots and actor programs, owned throughout the scene.
    pub(crate) animation: AnimationAssets,
    /// Package-owned texture handles used by body and selected weapons.
    pub(super) textures: Vec<Handle<Image>>,
    /// Palette data per entry of [`ModelAssets::textures`], changed by palette writes until teardown.
    pub(super) palettes: Vec<Option<IndexedTexture>>,
    /// Package-owned presentation metadata, authoritative until model replacement.
    pub(super) metadata: Option<ActorMetadata>,
    /// Motion joint of a symmetric ring, see [`MotionJoint::ring`](super::motion::MotionJoint::ring).
    pub(super) ring_joint: Option<usize>,
}

/// Binds a mesh group to its source joint.
pub(super) struct ModelPart {
    /// Zero-based source joint; absence selects the implicit motion root.
    pub joint: Option<usize>,
    /// Triangle geometry in Bevy model-local battle units.
    pub mesh: Handle<Mesh>,
    /// Scene-owned material template cloned for each actor, including its texture handle.
    pub material: Handle<ModelMaterial>,
    /// Index into the package textures that the group samples; absent for untextured groups.
    pub texture: Option<usize>,
}

/// Registers a prepared package while transferring ownership to the scene catalog.
pub(super) fn register(
    model: ActorModel,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    motions: &mut Assets<ActorMotion>,
) -> ModelAssets {
    let textures: Vec<_> = model
        .textures
        .into_iter()
        .map(|image| images.add(image))
        .collect();
    let parts = register_parts(model.parts, &textures, meshes, materials);
    ModelAssets {
        role: model.role,
        skeleton: model.skeleton,
        parts,
        animation: animation::register(model.animation, motions),
        textures,
        palettes: model.palettes,
        metadata: model.metadata,
        ring_joint: model.ring_joint,
    }
}

/// Supplies a selected weapon's polygon groups.
pub(crate) struct WeaponAssets {
    /// Polygon groups owned by the scene, attached to the weapon root.
    pub(super) parts: Vec<ModelPart>,
    /// Takes the red and green of the first group from Cloud's HP.
    pub(super) hp_color: bool,
}

/// Registers weapon geometry with the owning body's texture handles.
pub(super) fn register_weapon(
    weapon: PreparedWeapon,
    models: &[ModelAssets],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
) -> Result<WeaponAssets> {
    let model = models
        .get(weapon.model)
        .context("weapon texture owner is missing")?;
    Ok(WeaponAssets {
        parts: register_parts(weapon.parts, &model.textures, meshes, materials),
        hp_color: weapon.hp_color,
    })
}

/// Registers polygon groups with the caller-owned texture list.
fn register_parts(
    groups: Vec<ActorPart>,
    textures: &[Handle<Image>],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
) -> Vec<ModelPart> {
    let mut parts = Vec::new();
    for mut part in groups {
        let texture = part.texture;
        part.material
            .set_texture(part.texture.and_then(|index| textures.get(index).cloned()));
        parts.push(ModelPart {
            joint: part.joint,
            mesh: meshes.add(part.mesh),
            material: materials.add(part.material),
            texture,
        });
    }

    parts
}
