//! Prepares model bone offsets and spawns source-ordered skeletons.
//!
//! Scene loaders own the outer transform chain and mesh attachment policy.
//! [`HRC`] offsets use positive model-local Z; [`ModelDescriptor`] offsets convert
//! native Z to negative Bevy Z. Both use the parent's length. Animation binding
//! belongs to [`super::animation`](crate::model::animation).

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    battle::{JointParent, ModelDescriptor},
    ParentJoint, HRC,
};

/// Defines a bone beneath the implicit animation root.
#[derive(Clone, Copy)]
pub struct Joint {
    /// Parent source-joint index; absence selects the animation root.
    pub parent: Option<usize>,
    /// Parent-length offset along model-local Z, in the caller's scaled units.
    pub translation: Vec3,
    /// This bone's length in the caller's scaled units, retained for scene effects.
    pub length: f32,
}

/// Holds an acyclic skeleton whose source indices stay valid during spawning.
#[derive(Clone)]
pub struct Skeleton {
    /// Bones in source order; callers must preserve parent references and ordering.
    pub joints: Vec<Joint>,
}

impl Skeleton {
    /// Validates hierarchy references and converts bone lengths to the caller's units.
    pub fn prepare(source: &HRC, scale: f32) -> Result<Self> {
        let mut joints = Vec::with_capacity(source.joints.len());
        for joint in &source.joints {
            let (parent, offset) = match joint.parent_joint {
                ParentJoint::Root => (None, 0.0),
                ParentJoint::Joint(index) => {
                    let parent = source
                        .joints
                        .get(index)
                        .context("invalid skeleton parent")?;
                    (Some(index), parent.size * scale)
                }
            };
            let length = joint.size * scale;
            ensure!(
                length.is_finite() && offset.is_finite(),
                "non-finite scaled bone length"
            );
            joints.push(Joint {
                parent,
                translation: Vec3::new(0.0, 0.0, offset),
                length,
            });
        }
        for joint in &joints {
            let mut parent = joint.parent;
            let mut depth = 0;
            while let Some(index) = parent {
                depth += 1;
                ensure!(depth < joints.len(), "cyclic skeleton hierarchy");
                parent = joints.get(index).context("invalid skeleton parent")?.parent;
            }
        }
        Ok(Self { joints })
    }

    /// Converts a battle joint forest to Bevy model-local offsets at the caller's scale.
    ///
    /// Native child-local Z maps to negative Bevy Z. Parents must precede children.
    pub fn prepare_battle(source: &ModelDescriptor, scale: f32) -> Result<Self> {
        ensure!(
            scale.is_finite() && scale > 0.0,
            "invalid battle model scale"
        );
        let mut joints = Vec::with_capacity(source.joints.len());
        for (index, joint) in source.joints.iter().enumerate() {
            let (parent, offset) = match &joint.parent {
                JointParent::Root => (None, 0.0),
                JointParent::Joint { index: parent } => {
                    ensure!(*parent < index, "battle joint parent must precede child");
                    let joint = source
                        .joints
                        .get(*parent)
                        .context("missing battle joint parent")?;
                    (Some(*parent), -joint.length * scale)
                }
            };
            let length = joint.length * scale;
            ensure!(
                length.is_finite() && offset.is_finite(),
                "non-finite battle bone length"
            );
            joints.push(Joint {
                parent,
                translation: Vec3::new(0.0, 0.0, offset),
                length,
            });
        }
        Ok(Self { joints })
    }

    /// Spawns source-ordered bones below the supplied animation root.
    pub fn spawn(&self, commands: &mut Commands, root: Entity) -> Vec<Entity> {
        let entities: Vec<_> = self
            .joints
            .iter()
            .map(|joint| {
                commands
                    .spawn(Transform::from_translation(joint.translation))
                    .id()
            })
            .collect();
        for (entity, joint) in entities.iter().zip(&self.joints) {
            let parent = joint
                .parent
                .and_then(|index| entities.get(index))
                .cloned()
                .unwrap_or(root);
            commands.entity(*entity).insert(ChildOf(parent));
        }
        entities
    }
}
