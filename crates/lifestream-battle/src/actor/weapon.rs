//! Prepares weapon geometry and binds its motion to the actor playback clock.
//!
//! Body and weapon poses use separate motion assets and the same frame index.
//! The weapon root stays beneath actor placement, so home movement and facing
//! apply to both hierarchies. The scene owns weapon assets through teardown.
//! Ultima Weapon on a class `0` party model takes its first group's red and
//! green from Cloud's shown HP ([`DisplayedActor::shown_hp`]).

use super::{
    assets::{ActorMaterials, WeaponAssets},
    geometry,
    model::ActorPart,
    motion::{ActorMotion, MotionJoint},
};
use crate::{
    catalog::assets::{ModelPackage, ModelSection},
    combatant::{ActorIdentity, ActorSource},
    presentation::{resources::DisplayedActor, TransformSamples},
    status::periodic::PeriodicHp,
};
use lifestream_app::vfs::VFS;
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::Result;
use bevy::{camera::visibility::RenderLayers, mesh::VertexAttributeValues, prelude::*};
use lifestream_formats::{battle::ModelDescriptor, CharacterId};
use log::warn;

/// Holds a selected weapon's geometry before registration.
pub(crate) struct PreparedWeapon {
    /// Body package index owning the weapon's texture list.
    pub model: usize,
    /// Polygon groups in source order, attached to the weapon motion root.
    pub parts: Vec<ActorPart>,
    /// Takes the red and green of the first group from Cloud's HP.
    pub hp_color: bool,
}

/// Marks the first weapon group whose red and green follow Cloud's HP.
///
/// [`spawn`] inserts it for a class `0` party model that shows weapon member 15
/// (Ultima Weapon). [`refresh_hp_color`] reads it.
#[derive(Component)]
pub(crate) struct HpWeaponColor {
    /// Mask applied last; absent before the first refresh.
    mask: Option<u8>,
}

/// Attaches a weapon in Last using the body player's frame index.
///
/// The root publishes samples beneath actor placement. Visible materials belong
/// to this actor instance and remain authoritative until scene teardown.
pub(super) fn spawn(
    commands: &mut Commands,
    placement: Entity,
    player: Entity,
    weapon: &WeaponAssets,
    motion: &Handle<ActorMotion>,
    motions: &Assets<ActorMotion>,
    materials: &mut Assets<ModelMaterial>,
    visible_materials: &mut ActorMaterials,
) -> Option<Entity> {
    let first = motions.get(motion)?.frames.first()?;
    let rotation = first.rotations.first()?;
    let pose = Transform {
        translation: first.translation,
        rotation: *rotation,
        ..default()
    };
    let root = commands
        .spawn((
            pose,
            Visibility::default(),
            ChildOf(placement),
            TransformSamples {
                previous: pose,
                current: pose,
            },
            MotionJoint {
                player,
                track: Some(motion.clone()),
                index: 0,
                offset: Vec3::ZERO,
                ring: false,
            },
        ))
        .id();
    for (index, part) in weapon.parts.iter().enumerate() {
        let Some(material) = materials.get(&part.material).cloned() else {
            warn!("Weapon material template is missing");
            continue;
        };
        let material = materials.add(material);
        visible_materials.parts.push(material.clone());
        let group = commands
            .spawn((
                Mesh3d(part.mesh.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                RenderLayers::layer(SceneLayer::Battle.id()),
                ChildOf(root),
            ))
            .id();
        if weapon.hp_color && index == 0 {
            commands.entity(group).insert(HpWeaponColor { mask: None });
        }
    }
    Some(root)
}

/// Sets the red and green of each [`HpWeaponColor`] group from Cloud's current HP.
///
/// Runs each battle frame. The ratio is `hp * 0xffff / max_hp` of the shown HP and
/// displayed maximum, truncated, and
/// the mask is its high byte; it is `0` when Cloud is not in the party. Each
/// vertex gets red and green `blue & mask`, a bitwise AND and not a product.
/// Blue keeps its source value, so each refresh starts from the same input.
/// The mesh belongs to the weapon asset; every instance of it shows the same mask.
pub(crate) fn refresh_hp_color(
    mut groups: Query<(&Mesh3d, &mut HpWeaponColor)>,
    actors: Query<(&ActorIdentity, &DisplayedActor, Option<&PeriodicHp>)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if groups.is_empty() {
        return;
    }
    let mask = actors
        .iter()
        .find_map(|(identity, displayed, periodic)| match identity.source {
            ActorSource::Party {
                character: CharacterId::Cloud,
                ..
            } => {
                let preview = periodic.map_or(0, |periodic| periodic.preview());
                let hp = displayed.shown_hp(preview);
                Some((hp, displayed.snapshot.vitals.hp_max))
            }
            _ => None,
        })
        .and_then(|(hp, maximum)| {
            (u64::from(hp.min(maximum)) * 0xffff).checked_div(u64::from(maximum))
        })
        .and_then(|ratio| u8::try_from(ratio >> 8).ok())
        .unwrap_or(0);
    for (mesh, mut state) in &mut groups {
        if state.mask == Some(mask) {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            continue;
        };
        for color in colors.iter_mut() {
            // Vertex colors hold source bytes divided by 255.
            let blue = (color[2] * 255.0).round().clamp(0.0, 255.0) as u8;
            let value = f32::from(blue & mask) / 255.0;
            color[0] = value;
            color[1] = value;
        }
        state.mask = Some(mask);
    }
}

/// Loads selected weapon geometry when the descriptor provides that member.
pub(super) fn prepare(
    vfs: &VFS,
    number: u16,
    index: u8,
    model: usize,
    hp_color: bool,
) -> Result<Option<PreparedWeapon>> {
    let package = ModelPackage::actor(number)?;
    let descriptor: ModelDescriptor =
        vfs.get_parsed(&package.member(vfs, ModelSection::Descriptor)?)?;
    if u32::from(index) >= descriptor.weapon_count {
        return Ok(None);
    }
    let path = package.member(vfs, ModelSection::Weapon { index })?;
    // Weapons draw with the body textures, which the body converts before the weapon loads.
    let mut sentinels = vec![None; usize::try_from(descriptor.texture_count)?];
    let parts = geometry::prepare(vfs, &path, None, &mut sentinels)?;
    Ok(Some(PreparedWeapon {
        model,
        parts,
        hp_color,
    }))
}
