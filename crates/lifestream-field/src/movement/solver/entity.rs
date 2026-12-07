//! Entity probe collision for field movement.

use crate::entity::FieldEntity;

use bevy::prelude::*;
use lifestream_vm_field::EntityIndex;

use super::truncated_field_xy;

/// Maximum vertical distance that allows movement entity collision.
const ENTITY_COLLISION_Z_THRESHOLD: f32 = 128.0;

/// Another field model that can participate in movement collision.
pub(crate) struct EntityCollisionSource {
    /// The Bevy entity used to exclude the current mover.
    pub entity: Entity,
    /// The field VM entity index for trigger dispatch.
    pub entity_index: EntityIndex,
    /// The current world-space position of the field model.
    pub position: Vec3,
    /// The collision radius of the field model in field units.
    pub radius: f32,
    /// Whether this field model blocks movement for other entities.
    pub solid: bool,
}

/// A movement probe overlap with another solid entity.
pub(super) struct ProbeEntityCollision {
    /// The [`EntityIndex`] of the collided field entity.
    pub(super) entity_index: EntityIndex,
}

/// Returns all solid entity overlaps for an accepted movement probe.
pub(super) fn entity_probe_collisions(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    probe_position: &Vec3,
    entity_collision_sources: &[EntityCollisionSource],
) -> Vec<ProbeEntityCollision> {
    let mut collisions = Vec::new();
    let probe_position = truncated_field_xy(*probe_position);

    for entity_collision_source in entity_collision_sources {
        if entity_collision_source.entity == moving_entity || !entity_collision_source.solid {
            continue;
        }

        let source_position = truncated_field_xy(entity_collision_source.position);

        if (source_position.z - probe_position.z).abs() >= ENTITY_COLLISION_Z_THRESHOLD {
            continue;
        }

        let dx = source_position.x - probe_position.x;
        let dy = source_position.y - probe_position.y;
        let collision_distance =
            (field_entity.collision_radius + entity_collision_source.radius) * 0.5;

        if dx * dx + dy * dy < collision_distance * collision_distance {
            collisions.push(ProbeEntityCollision {
                entity_index: entity_collision_source.entity_index.clone(),
            });
        }
    }

    collisions
}
