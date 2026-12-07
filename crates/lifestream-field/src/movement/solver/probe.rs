//! Movement probe construction and walkmesh boundary checks.
//!
//! The solver tests a center probe plus three radius probes for each retry.
//! This module owns that probe footprint, walkmesh adjacency traversal, locked
//! triangle rejection, and entity overlap collection. It reports the accepted
//! or blocked state without mutating the entity's current walkmesh triangle.
//! Probe traversal classifies only the probe endpoint and follows adjacency in
//! field edge order until that endpoint belongs to a triangle or reaches a
//! closed or locked edge.

use crate::{
    entity::FieldEntity,
    map::walkmesh::{FieldWalkmesh, WalkmeshID, WalkmeshTriangle},
    movement::diagnostics::{FieldMovementProbe, FieldMovementProbeKind},
};

use super::{
    entity::{entity_probe_collisions, EntityCollisionSource, ProbeEntityCollision},
    projection,
    steering::{rotate_flat_direction, RAW_STEERING_STEP},
    truncated_field_xy, BlockedWalkmeshBorder, MOVEMENT_PROGRESS_EPSILON,
};
use bevy::prelude::*;
use lifestream_vm_field::EntityIndex;

/// Raw field-angle offset for side movement probes.
const RAW_SIDE_PROBE_OFFSET: i8 = 0x20;
/// Maximum traversable walkmesh handoffs followed by a probe.
const MAX_PROBE_HANDOFFS: usize = 16;

/// Traverses adjacency until the probe endpoint belongs to a walkmesh triangle.
///
/// Also returns the triangle where the traversal stopped: the accepting
/// triangle, or the triangle whose closed or locked edge blocked the probe.
fn traverse_probe_endpoint<'a>(
    start_triangle: &'a WalkmeshTriangle,
    end_position: Vec3,
    probe_offset: &Vec3,
    walkmeshes: &'a FieldWalkmesh,
) -> (ProbeBoundaryResult, &'a WalkmeshTriangle) {
    let mut current_triangle = start_triangle;

    for _ in 0..MAX_PROBE_HANDOFFS {
        // Probes classify Q19.12 X/Y as integer field coordinates, while
        // accepted center movement keeps fractional field-world X/Y.
        let classified_position = truncated_field_xy(end_position);
        let Some(edge_index) =
            outside_edge_containing_endpoint(current_triangle, classified_position)
        else {
            let Some(z) =
                current_triangle.project_z_from_xy(classified_position.x, classified_position.y)
            else {
                return (
                    ProbeBoundaryResult::Blocked(blocked_border(current_triangle, 0, probe_offset)),
                    current_triangle,
                );
            };
            return (
                ProbeBoundaryResult::Accepted(AcceptedProbe {
                    position: Vec3::new(end_position.x, end_position.y, z),
                    triangle_id: current_triangle.id,
                }),
                current_triangle,
            );
        };

        let Some(adjacent_id) = current_triangle.border_connections[edge_index] else {
            return (
                ProbeBoundaryResult::Blocked(blocked_border(
                    current_triangle,
                    edge_index,
                    probe_offset,
                )),
                current_triangle,
            );
        };
        let Some(adjacent_triangle) = projection::walkmesh_triangle_by_id(&adjacent_id, walkmeshes)
        else {
            return (
                ProbeBoundaryResult::Blocked(blocked_border(
                    current_triangle,
                    edge_index,
                    probe_offset,
                )),
                current_triangle,
            );
        };
        if adjacent_triangle.locked {
            return (
                ProbeBoundaryResult::Blocked(blocked_border(
                    current_triangle,
                    edge_index,
                    probe_offset,
                )),
                current_triangle,
            );
        }

        current_triangle = adjacent_triangle;
    }

    (
        ProbeBoundaryResult::Blocked(blocked_border(current_triangle, 0, probe_offset)),
        current_triangle,
    )
}

/// Returns the first edge whose outside half-plane contains the truncated probe endpoint.
///
/// X/Y are field-world coordinates truncated toward zero before this check.
fn outside_edge_containing_endpoint(
    triangle: &WalkmeshTriangle,
    end_position: Vec3,
) -> Option<usize> {
    let classified_position = Vec3::new(
        end_position.x.trunc(),
        end_position.y.trunc(),
        end_position.z,
    );

    for (edge_index, start) in triangle.triangle.vertices.iter().enumerate() {
        let end = triangle.triangle.vertices[(edge_index + 1) % 3];
        let end_side = edge_side(*start, end, classified_position);
        if end_side < -MOVEMENT_PROGRESS_EPSILON {
            return Some(edge_index);
        }
    }

    None
}

/// Accepted walkmesh state for a probe.
pub(super) struct AcceptedProbe {
    /// Probe position after Z projection in field world units.
    pub(super) position: Vec3,
    /// Walkmesh triangle reached by this probe.
    pub(super) triangle_id: WalkmeshID,
}

/// Boundary-check result for a probe.
pub(super) enum ProbeBoundaryResult {
    /// The probe stayed on or traversed to a valid walkmesh triangle.
    Accepted(AcceptedProbe),
    /// The probe hit a missing or locked walkmesh border.
    Blocked(BlockedWalkmeshBorder),
}

/// Boundary and entity collision flags for a retry.
pub(super) struct RetryProbeResult {
    /// Center probe boundary result.
    pub(super) center: ProbeBoundaryResult,
    /// Forward probe boundary result.
    pub(super) forward: ProbeBoundaryResult,
    /// Left probe boundary result.
    pub(super) left: ProbeBoundaryResult,
    /// Right probe boundary result.
    pub(super) right: ProbeBoundaryResult,
    /// Entity collisions collected from the forward probe.
    pub(super) forward_entities: Vec<ProbeEntityCollision>,
    /// Entity collisions collected from the left probe.
    pub(super) left_entities: Vec<ProbeEntityCollision>,
    /// Entity collisions collected from the right probe.
    pub(super) right_entities: Vec<ProbeEntityCollision>,
    /// Probe positions tested during this retry in field world units.
    pub(super) debug_probes: Vec<FieldMovementProbe>,
    /// Triangle where the forward probe traversal stopped, accepted or blocked.
    pub(super) forward_end: WalkmeshID,
}

impl RetryProbeResult {
    /// Returns whether every walkmesh and entity probe passed.
    pub(super) fn accepted(&self) -> bool {
        self.boundaries_clear()
            && self.forward_entities.is_empty()
            && self.left_entities.is_empty()
            && self.right_entities.is_empty()
    }

    /// Returns whether every walkmesh probe passed.
    pub(super) fn boundaries_clear(&self) -> bool {
        matches!(self.center, ProbeBoundaryResult::Accepted(_))
            && matches!(self.forward, ProbeBoundaryResult::Accepted(_))
            && matches!(self.left, ProbeBoundaryResult::Accepted(_))
            && matches!(self.right, ProbeBoundaryResult::Accepted(_))
    }

    /// Returns whether any entity probe collided.
    pub(super) fn has_entity_collision(&self) -> bool {
        !self.forward_entities.is_empty()
            || !self.left_entities.is_empty()
            || !self.right_entities.is_empty()
    }

    /// Returns the entity contacts collected by all radius probes.
    pub(super) fn entity_contacts(&self) -> Vec<EntityIndex> {
        let mut contacts = Vec::new();
        for collision in self
            .forward_entities
            .iter()
            .chain(self.left_entities.iter())
            .chain(self.right_entities.iter())
        {
            if !contacts
                .iter()
                .any(|entity_index| entity_index == &collision.entity_index)
            {
                contacts.push(collision.entity_index.clone());
            }
        }
        contacts
    }
}

/// Evaluates a retry's center and radius probes.
///
/// The center, forward and right probes start from `current_triangle`, the
/// mover's own triangle. The left probe starts from `left_start`. The original
/// starts its first left probe from the mover's triangle, but later retries
/// from the triangle where the previous retry's forward probe stopped, so a
/// left probe can pass a closed edge of the mover's triangle there.
pub(super) fn evaluate_retry(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    current_triangle: &WalkmeshTriangle,
    left_start: &WalkmeshTriangle,
    candidate_center: Vec3,
    flat_candidate_direction: Vec3,
    entity_collision_sources: &[EntityCollisionSource],
    walkmeshes: &FieldWalkmesh,
) -> RetryProbeResult {
    let center_position = candidate_center;
    let center_offset = Vec3::ZERO;
    let forward_offset =
        radius_probe_offset(flat_candidate_direction, 0, field_entity.collision_radius);
    let left_offset = radius_probe_offset(
        flat_candidate_direction,
        RAW_SIDE_PROBE_OFFSET,
        field_entity.collision_radius,
    );
    let right_offset = radius_probe_offset(
        flat_candidate_direction,
        -RAW_SIDE_PROBE_OFFSET,
        field_entity.collision_radius,
    );
    let forward_position = candidate_center + forward_offset;
    let left_position = candidate_center + left_offset;
    let right_position = candidate_center + right_offset;

    let (center, _) = traverse_probe_endpoint(
        current_triangle,
        center_position,
        &center_offset,
        walkmeshes,
    );
    let (forward, forward_end) = traverse_probe_endpoint(
        current_triangle,
        forward_position,
        &forward_offset,
        walkmeshes,
    );
    let (left, _) = traverse_probe_endpoint(left_start, left_position, &left_offset, walkmeshes);
    let (right, _) =
        traverse_probe_endpoint(current_triangle, right_position, &right_offset, walkmeshes);
    let debug_probes = vec![
        debug_probe(FieldMovementProbeKind::Center, center_position, &center),
        debug_probe(FieldMovementProbeKind::Forward, forward_position, &forward),
        debug_probe(FieldMovementProbeKind::Left, left_position, &left),
        debug_probe(FieldMovementProbeKind::Right, right_position, &right),
    ];

    let forward_entities = entity_collisions_for_boundary(
        moving_entity,
        field_entity,
        &forward,
        entity_collision_sources,
    );
    let left_entities = entity_collisions_for_boundary(
        moving_entity,
        field_entity,
        &left,
        entity_collision_sources,
    );
    let right_entities = entity_collisions_for_boundary(
        moving_entity,
        field_entity,
        &right,
        entity_collision_sources,
    );

    RetryProbeResult {
        center,
        forward,
        left,
        right,
        forward_entities,
        left_entities,
        right_entities,
        debug_probes,
        forward_end: forward_end.id,
    }
}

/// Returns a radius-probe endpoint offset in field world units.
fn radius_probe_offset(flat_direction: Vec3, raw_angle_offset: i8, radius: f32) -> Vec3 {
    let offset_direction =
        rotate_flat_direction(&flat_direction, raw_angle_offset).unwrap_or(flat_direction);
    offset_direction * radius
}

/// Returns a signed half-plane value for a field-world point relative to an edge.
fn edge_side(start: Vec3, end: Vec3, point: Vec3) -> f32 {
    let edge = end - start;
    let to_point = point - start;
    edge.y * to_point.x - edge.x * to_point.y
}

/// Builds a debug probe record from a walkmesh boundary result.
fn debug_probe(
    kind: FieldMovementProbeKind,
    position: Vec3,
    boundary: &ProbeBoundaryResult,
) -> FieldMovementProbe {
    match boundary {
        ProbeBoundaryResult::Accepted(accepted_probe) => FieldMovementProbe {
            kind,
            position: accepted_probe.position,
            accepted: true,
        },
        ProbeBoundaryResult::Blocked(_) => FieldMovementProbe {
            kind,
            position,
            accepted: false,
        },
    }
}

/// Builds blocked-border metadata from a triangle edge.
fn blocked_border(
    triangle: &WalkmeshTriangle,
    edge_index: usize,
    probe_offset: &Vec3,
) -> BlockedWalkmeshBorder {
    let start = triangle.triangle.vertices[edge_index];
    let end = triangle.triangle.vertices[(edge_index + 1) % 3];
    let edge = end - start;
    let edge_dot_probe = edge.x * probe_offset.x + edge.y * probe_offset.y;
    let steering_step = if edge_dot_probe < 0.0 {
        -RAW_STEERING_STEP
    } else {
        RAW_STEERING_STEP
    };

    BlockedWalkmeshBorder {
        start,
        end,
        steering_step,
    }
}

/// Returns entity collisions for an accepted radius probe.
fn entity_collisions_for_boundary(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    boundary: &ProbeBoundaryResult,
    entity_collision_sources: &[EntityCollisionSource],
) -> Vec<ProbeEntityCollision> {
    let ProbeBoundaryResult::Accepted(accepted_probe) = boundary else {
        return Vec::new();
    };

    entity_probe_collisions(
        moving_entity,
        field_entity,
        &accepted_probe.position,
        entity_collision_sources,
    )
}
