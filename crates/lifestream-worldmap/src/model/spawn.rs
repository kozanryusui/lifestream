//! Creates actor-owned bone hierarchies from boot model assets.
//!
//! Boot catalogs retain immutable asset handles. Despawning an instance removes
//! its animated joints and rigid parts without affecting other actors. Model
//! materials bend distant vertices after Bevy's visibility checks.

use crate::WorldSceneEntity;
use lifestream_render::model::{animation, ModelMaterial};

use super::{ActorMaterials, ModelAssets};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::NoFrustumCulling, prelude::*};

impl ModelAssets {
    /// Queues an actor instance after validating its source assets.
    pub fn spawn(
        &self,
        commands: &mut Commands,
        materials: &mut Assets<ModelMaterial>,
    ) -> Result<Entity> {
        ensure!(
            self.parts
                .iter()
                .all(|(joint, _, _)| *joint < self.skeleton.joints.len()),
            "invalid model hierarchy"
        );
        // Validate every material before queuing entities so a missing source
        // cannot leave a partial actor hierarchy in the next command flush.
        let sources: Vec<_> = self
            .parts
            .iter()
            .map(|(_, _, material)| {
                materials
                    .get(material)
                    .context("missing catalog model material")
                    .cloned()
            })
            .collect::<Result<_>>()?;
        let actor = commands
            .spawn((
                Transform::default(),
                Visibility::default(),
                WorldSceneEntity::new(),
                AnimationPlayer::default(),
                AnimationGraphHandle(self.graph.clone()),
            ))
            .id();
        let root = commands
            .spawn((Transform::default(), Visibility::default(), ChildOf(actor)))
            .id();
        let joints = self.skeleton.spawn(commands, root);
        for entity in &joints {
            commands.entity(*entity).insert(Visibility::default());
        }
        animation::bind(
            commands,
            "world",
            actor,
            root,
            joints.iter().cloned().enumerate(),
        );
        let mut handles = Vec::new();
        let mut light_joints = Vec::new();
        for ((joint, mesh, _), source) in self.parts.iter().zip(sources) {
            if let Some(parent) = joints.get(*joint) {
                let material = materials.add(source);
                handles.push(material.clone());
                light_joints.push((*parent, material.clone()));
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    NoFrustumCulling,
                    ChildOf(*parent),
                ));
            }
        }
        commands.entity(actor).insert(ActorMaterials {
            handles,
            joints: light_joints,
        });
        Ok(actor)
    }
}
