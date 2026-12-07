//! Field-model runtime components identify roots, joints, and rendered meshes.

use bevy::prelude::*;

/// Marks a field model root that has not drawn yet.
///
/// The loader spawns every model root hidden with this marker.
/// [`crate::animation`] shows the root and removes the marker after the first
/// fixed frame that ran the field scripts and the animation step, so a model
/// never draws the pose or visibility it had before its scripts ran.
#[derive(Component, Debug)]
pub struct FieldModelUnpresented;

/// Marks the root entity of a loaded field model.
///
/// Collision and movement-speed state are attached later through
/// [`crate::entity::FieldEntity`] when a field VM entity is assigned.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldModel {
    /// Field-local model index from the loaded [`crate::Field`].
    pub id: usize,
    /// Uniform model-to-native-field scale derived as `raw / 4096.0 * 30.4309`.
    pub scale: f32,
}

/// Marks an HRC skeleton joint loaded below the animation root.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldModelJoint {
    /// HRC joint index in source skeleton order.
    pub index: usize,
}

/// Marks the animation root joint that receives root-joint animation curves.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldModelAnimationRootJoint {
    /// Field-local model index from the loaded [`crate::Field`].
    pub field_model_id: usize,
}

/// Marks the display offset joint in the model hierarchy.
///
/// Script display offsets write a world-space visual displacement to this joint's
/// translation. Because it sits above the rotation joint in the hierarchy and
/// the root carries identity rotation, the offset remains in world space
/// regardless of the entity's facing direction.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldDisplayOffsetJoint;

/// Marks the rotation joint in the model hierarchy.
///
/// Entity facing direction is applied here instead of the root so that the
/// model rotates at its visually displaced position rather than the logical
/// position.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldModelRotationJoint;

/// Marks the field-specific visibility gate above a model skeleton.
///
/// Field model loading produces the component with the gate's initial
/// [`Visibility`]. Startup compatibility systems can replace that state after
/// entity binding.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct FieldModelRenderGate {
    /// Field-local model index whose metadata gate this entity owns.
    pub field_model_id: usize,
}

/// References to the display offset and rotation joints spawned as part of
/// the model hierarchy. Stored on the root entity alongside [`FieldModel`]
/// so that movement systems can write to these child joints.
#[derive(Component, Debug, Clone, Copy)]
pub struct FieldModelJoints {
    /// The entity holding the display offset translation.
    pub display_offset: Entity,
    /// The entity holding the entity facing rotation.
    pub rotation: Entity,
}

/// References to the skinned mesh entities that render this field model.
///
/// Stored on the root entity alongside [`FieldModel`] so that systems such
/// as visibility toggling can locate the rendered meshes without iterating
/// all [`bevy::mesh::skinning::SkinnedMesh`] entities.
#[derive(Component, Debug, Clone)]
pub struct FieldModelMeshEntities {
    /// The Bevy entities that hold [`bevy::mesh::skinning::SkinnedMesh`] components for this model.
    pub meshes: Vec<Entity>,
}
