//! Constructs skeleton instances and their private visible materials.
//!
//! Combat and auxiliary placements supply the parent entity. Instances own their
//! motion player, joint point bindings and material handles beneath that parent.

use super::{
    assets::{ActorMaterials, ModelAssets},
    motion::{ActorMotion, MotionClock, MotionJoint, MotionPlayback},
    points::{PointBindings, PointJoint},
};
use crate::presentation::TransformSamples;
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Supplies the entities and materials constructed beneath an actor placement.
pub(super) struct ModelInstance {
    /// Instance-owned entity selecting and publishing motion frames.
    pub player: Entity,
    /// Instance-owned source point hierarchy, authoritative until teardown.
    pub bindings: PointBindings,
    /// Instance-owned material handles used by appearance presentation.
    pub materials: ActorMaterials,
    /// Instance-owned body polygon group entities in source group order.
    pub groups: Vec<Entity>,
}

/// Constructs a model at its initial pose beneath the supplied placement.
///
/// The model's initial motion and every material template must exist. Failure
/// leaves any queued children owned by the placement for caller cancellation.
/// The supplied [`MotionClock`] starts at frame zero.
pub(super) fn spawn(
    commands: &mut Commands,
    placement: Entity,
    actor: &ModelAssets,
    motions: &Assets<ActorMotion>,
    materials: &mut Assets<ModelMaterial>,
    clock: MotionClock,
) -> Result<ModelInstance> {
    let body = actor
        .animation
        .motions
        .get(actor.animation.initial)
        .and_then(|outcome| outcome.as_ref().ok())
        .context("initial body motion is unavailable")?;
    let first = motions
        .get(body)
        .and_then(|motion| motion.frames.first())
        .context("initial body motion has no frames")?;
    let rotation = first
        .rotations
        .first()
        .context("initial motion has no root rotation")?;
    let pose = Transform {
        translation: first.translation,
        rotation: *rotation,
        ..default()
    };
    let player = commands
        .spawn((
            pose,
            MotionPlayback {
                motion: body.clone(),
                slot: actor.animation.initial,
                frame: 0,
                clock,
            },
            Visibility::default(),
            ChildOf(placement),
            TransformSamples {
                previous: pose,
                current: pose,
            },
        ))
        .id();
    let joints = actor.skeleton.spawn(commands, player);
    let mut bindings = PointBindings {
        weapon: None,
        joints: vec![PointJoint {
            entity: player,
            parent: None,
        }],
    };
    bindings.joints.extend(
        joints
            .iter()
            .zip(&actor.skeleton.joints)
            .map(|(entity, joint)| PointJoint {
                entity: *entity,
                parent: Some(joint.parent.map_or(0, |index| index.saturating_add(1))),
            }),
    );
    commands.entity(player).insert(MotionJoint {
        player,
        track: None,
        index: 0,
        offset: Vec3::ZERO,
        ring: false,
    });
    for (index, (entity, joint)) in joints.iter().zip(&actor.skeleton.joints).enumerate() {
        let Some(rotation) = first.rotations.get(index.saturating_add(1)) else {
            continue;
        };
        let pose = Transform {
            translation: joint.translation,
            rotation: *rotation,
            ..default()
        };
        commands.entity(*entity).insert((
            Visibility::default(),
            pose,
            TransformSamples {
                previous: pose,
                current: pose,
            },
            MotionJoint {
                player,
                track: None,
                index: index.saturating_add(1),
                offset: joint.translation,
                ring: actor.ring_joint == Some(index.saturating_add(1)),
            },
        ));
    }
    let mut visible_materials = ActorMaterials { parts: Vec::new() };
    let mut groups = Vec::new();
    for part in &actor.parts {
        let parent = match part.joint {
            Some(index) => {
                let Some(joint) = joints.get(index) else {
                    bail!("actor mesh has a missing joint {index}");
                };
                *joint
            }
            None => player,
        };
        let Some(material) = materials.get(&part.material).cloned() else {
            bail!("actor material template is missing");
        };
        let material = materials.add(material);
        visible_materials.parts.push(material.clone());
        let group = commands
            .spawn((
                Mesh3d(part.mesh.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::Inherited,
                RenderLayers::layer(SceneLayer::Battle.id()),
                ChildOf(parent),
            ))
            .id();
        groups.push(group);
    }
    Ok(ModelInstance {
        player,
        bindings,
        materials: visible_materials,
        groups,
    })
}
