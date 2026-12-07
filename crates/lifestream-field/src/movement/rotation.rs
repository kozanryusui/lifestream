//! FF7 field rotation helpers and VM-authored facing updates.

use crate::simulation::FieldSimulation;
use crate::{body::FieldBody, movement::turn::FieldMovementTurn};

use bevy::prelude::*;
use lifestream_vm_field::{EntityCompletionKind, EntityIndex, FieldRotation};

use std::f32::consts::TAU;

const FF7_ROTATION_OFFSET_RADIANS: f32 = std::f32::consts::PI * 1.5;

/// Frame-local record of entities whose facing direction came from the VM.
///
/// Cleared before each field VM tick. Locomotion-facing resolution reads this
/// so explicit script direction updates are not overwritten later in the same
/// field frame.
#[derive(Resource, Debug, Default)]
pub(crate) struct FieldVmDirectionAuthorityFrame {
    /// Entity indices that received explicit VM direction updates this frame.
    pub entity_indices: Vec<EntityIndex>,
}

/// Extension trait for converting FF7 field rotations into Bevy rotations.
pub trait FieldRotationQuatExt {
    /// Converts a FF7 field rotation into the matching Bevy [`Quat`].
    ///
    /// FF7 stores one full turn as `0..=255`, and we need
    /// an additional 180-degree offset so the facing direction matches
    /// Bevy's coordinate conventions.
    fn to_quat(&self) -> Quat;

    /// Converts one Bevy rotation into the nearest FF7 field-facing value.
    fn from_quat(rotation: &Quat) -> Self
    where
        Self: Sized;
}

impl FieldRotationQuatExt for FieldRotation {
    fn to_quat(&self) -> Quat {
        let rotation = ((f32::from(self.raw())) / 256.0 * 360.0 + 270.0).to_radians();
        Quat::from_rotation_z(rotation)
    }

    fn from_quat(rotation: &Quat) -> Self {
        let (_, _, angle) = rotation.to_euler(EulerRot::XYZ);
        let normalized = (angle.rem_euclid(TAU) - FF7_ROTATION_OFFSET_RADIANS).rem_euclid(TAU);
        let raw = ((normalized / TAU) * 256.0).round() as i32;
        Self::from_raw(raw.rem_euclid(256) as u8)
    }
}

/// Turns a body to a script direction without drawing the turn.
///
/// Cancels a running turn of the entity, completes its turn wait and records
/// the entity in the [`FieldVmDirectionAuthorityFrame`], so locomotion of the
/// same tick keeps the facing.
pub(crate) fn face_body(
    entity: Entity,
    entity_index: &EntityIndex,
    body: &mut FieldBody,
    direction: &FieldRotation,
    commands: &mut Commands,
    authority: &mut FieldVmDirectionAuthorityFrame,
    simulation: &mut FieldSimulation,
) {
    authority.entity_indices.push(entity_index.clone());
    commands.entity(entity).remove::<FieldMovementTurn>();
    simulation.complete(entity_index.clone(), EntityCompletionKind::Turn);
    body.face(direction.to_quat());
}
