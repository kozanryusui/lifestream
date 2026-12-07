//! Wall-slide candidate validation for field movement.
//!
//! This module owns the slide rules that sit on top of the field movement probe
//! retry loop. The parent solver supplies blocked radius-probe borders and the
//! retry context. This module validates wall-parallel movement through the same
//! center and radius probes before returning an accepted endpoint.

use crate::{
    entity::FieldEntity,
    map::walkmesh::{FieldWalkmesh, WalkmeshTriangle},
    movement::diagnostics::FieldMovementProbe,
};

use super::{
    entity::EntityCollisionSource,
    probe::{evaluate_retry, AcceptedProbe, ProbeBoundaryResult, RetryProbeResult},
    projection::project_direction_to_walkmesh,
    requested_distance_with_target_limit, BlockedWalkmeshBorder, CoordinateEscape,
    MovementTargetLimit,
};
use bevy::prelude::*;

/// Maximum squared endpoint difference for treating blocked edges as the same border.
/// Units are squared field world units. This tolerance lets radius probes that hit
/// the same walkmesh edge classify as the same wall when projection math produces
/// small endpoint differences.
const BORDER_EQUIVALENCE_EPSILON_SQ: f32 = 0.01;
/// Minimum dot product for treating valid slide directions as compatible.
/// The dot product is dimensionless. Values below `0.85` mean valid wall slides
/// differ by more than about 32 degrees, which covers shallow-corner oscillation
/// where two walls alternately accept movement in different directions.
const MIN_COMPATIBLE_SLIDE_DIRECTION_DOT: f32 = 0.85;
/// Minimum requested-direction tangent component for blocked-border slide candidates.
/// The dot product is dimensionless. Values below this constant are treated as a push
/// into the wall instead of a slide request, preventing perpendicular input from
/// choosing an arbitrary wall tangent.
const MIN_BLOCKED_SLIDE_TANGENT_DOT: f32 = 0.8;

/// An accepted wall-slide endpoint and its movement direction.
pub(super) struct AcceptedSlide {
    /// Accepted center probe after Z projection in field world units.
    pub(super) center: AcceptedProbe,
    /// Wall-parallel movement direction projected onto the current walkmesh plane.
    pub(super) direction: Vec3,
}

/// Returns a validated slide center along the blocked wall border.
pub(super) fn accepted_slide_center(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    current_position: &Vec3,
    current_triangle: &WalkmeshTriangle,
    requested_distance: f32,
    accepted_direction: &Vec3,
    slide_border: Option<&BlockedWalkmeshBorder>,
    entity_collision_sources: &[EntityCollisionSource],
    walkmeshes: &FieldWalkmesh,
    target_limit: &MovementTargetLimit,
    debug_probes: &mut Vec<FieldMovementProbe>,
) -> Option<AcceptedSlide> {
    let slide_border = slide_border?;
    let flat_tangent = slide_border_tangent(slide_border, accepted_direction)?;
    accepted_slide_direction(
        moving_entity,
        field_entity,
        current_triangle,
        flat_tangent,
        current_position,
        requested_distance,
        entity_collision_sources,
        walkmeshes,
        target_limit,
        debug_probes,
    )
}

/// Returns the preferred valid slide unless valid slide directions conflict.
pub(super) fn validated_radius_probe_slide(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    current_position: &Vec3,
    current_triangle: &WalkmeshTriangle,
    requested_distance: f32,
    requested_direction: &Vec3,
    retry: &RetryProbeResult,
    entity_collision_sources: &[EntityCollisionSource],
    walkmeshes: &FieldWalkmesh,
    target_limit: &MovementTargetLimit,
    debug_probes: &mut Vec<FieldMovementProbe>,
) -> Option<AcceptedSlide> {
    let mut validated_candidates = Vec::new();

    // Validate every blocked-border slide candidate before choosing one. This
    // distinguishes a slideable wall transition from a shallow corner where two
    // walls both accept movement but point the player in conflicting directions.
    for slide_candidate in radius_probe_slide_candidates(retry) {
        if !slide_has_tangent_component(slide_candidate, requested_direction) {
            continue;
        }
        if let Some(slide) = accepted_slide_center(
            moving_entity,
            field_entity,
            current_position,
            current_triangle,
            requested_distance,
            requested_direction,
            Some(slide_candidate),
            entity_collision_sources,
            walkmeshes,
            target_limit,
            debug_probes,
        ) {
            validated_candidates.push(slide);
        }
    }

    let flat_requested_direction = flat_requested_direction(requested_direction)?;
    let (selected_index, selected_direction) =
        selected_slide_candidate(&validated_candidates, &flat_requested_direction)?;

    // Multiple valid candidates are safe only when their wall-parallel
    // directions agree. Conflicting directions caused frame-to-frame corner
    // oscillation, because each frame could choose a different wall.
    for (candidate_index, candidate) in validated_candidates.iter().enumerate() {
        if candidate_index == selected_index {
            continue;
        }
        let direction_dot = selected_direction.dot(candidate.direction);
        if direction_dot < MIN_COMPATIBLE_SLIDE_DIRECTION_DOT {
            return None;
        }
    }

    Some(validated_candidates.swap_remove(selected_index))
}

/// Returns whether the requested direction has enough component along the wall.
pub(super) fn slide_has_tangent_component(
    border: &BlockedWalkmeshBorder,
    requested_direction: &Vec3,
) -> bool {
    let Some(edge_tangent) = Vec3::new(
        border.end.x - border.start.x,
        border.end.y - border.start.y,
        0.0,
    )
    .try_normalize() else {
        return false;
    };
    let Some(flat_requested) = flat_requested_direction(requested_direction) else {
        return false;
    };
    // Only the tangent magnitude matters here. The slide direction itself is
    // chosen later from the requested movement so both edge windings work.
    edge_tangent.dot(flat_requested).abs() >= MIN_BLOCKED_SLIDE_TANGENT_DOT
}

/// Returns a validated slide center for a flat slide direction.
fn accepted_slide_direction(
    moving_entity: Entity,
    field_entity: &FieldEntity,
    current_triangle: &WalkmeshTriangle,
    flat_direction: Vec3,
    current_position: &Vec3,
    requested_distance: f32,
    entity_collision_sources: &[EntityCollisionSource],
    walkmeshes: &FieldWalkmesh,
    target_limit: &MovementTargetLimit,
    debug_probes: &mut Vec<FieldMovementProbe>,
) -> Option<AcceptedSlide> {
    let slide_direction =
        project_direction_to_walkmesh(&flat_direction, &current_triangle.triangle)?;
    let slide_distance = requested_distance_with_target_limit(
        current_position,
        &slide_direction,
        requested_distance,
        target_limit,
        CoordinateEscape::Disabled,
    )?;
    let slide_center = *current_position + slide_direction * slide_distance;
    let retry_result = evaluate_retry(
        moving_entity,
        field_entity,
        current_triangle,
        current_triangle,
        slide_center,
        flat_direction,
        entity_collision_sources,
        walkmeshes,
    );
    debug_probes.extend(retry_result.debug_probes.iter().cloned());

    if !retry_result.accepted() {
        return None;
    }

    match retry_result.center {
        ProbeBoundaryResult::Accepted(center) => Some(AcceptedSlide {
            center,
            direction: slide_direction,
        }),
        ProbeBoundaryResult::Blocked(_) => None,
    }
}

/// Returns the wall-edge tangent that points closest to the accepted movement.
fn slide_border_tangent(border: &BlockedWalkmeshBorder, accepted_direction: &Vec3) -> Option<Vec3> {
    let edge = border.end - border.start;
    let tangent = Vec3::new(edge.x, edge.y, 0.0).try_normalize()?;
    let accepted_flat =
        Vec3::new(accepted_direction.x, accepted_direction.y, 0.0).try_normalize()?;

    if tangent.dot(accepted_flat) >= 0.0 {
        Some(tangent)
    } else {
        Some(-tangent)
    }
}

/// Returns the slide candidate most aligned with the requested direction.
fn selected_slide_candidate(
    candidates: &[AcceptedSlide],
    requested_direction: &Vec3,
) -> Option<(usize, Vec3)> {
    let mut selected_index = None;
    let mut selected_direction = Vec3::ZERO;
    let mut selected_alignment = f32::NEG_INFINITY;

    // Candidate order remains the tie-breaker. The primary choice is the
    // direction that preserves the most of the requested input, so moving down
    // near a corner favors a downward wall slide over a sideways one.
    for (candidate_index, candidate) in candidates.iter().enumerate() {
        let alignment = candidate.direction.dot(*requested_direction);
        if selected_index.is_none() || alignment > selected_alignment {
            selected_index = Some(candidate_index);
            selected_direction = candidate.direction;
            selected_alignment = alignment;
        }
    }

    selected_index.map(|index| (index, selected_direction))
}

/// Returns the requested direction in flat field world space.
fn flat_requested_direction(requested_direction: &Vec3) -> Option<Vec3> {
    Vec3::new(requested_direction.x, requested_direction.y, 0.0).try_normalize()
}

/// Returns blocked radius-probe borders in wall-slide preference order.
fn radius_probe_slide_candidates(retry: &RetryProbeResult) -> Vec<&BlockedWalkmeshBorder> {
    let forward = blocked_border_from_boundary(&retry.forward);
    let left = blocked_border_from_boundary(&retry.left);
    let right = blocked_border_from_boundary(&retry.right);
    let mut candidates = Vec::new();

    // Prefer the forward wall because it represents the intended movement
    // blocker. Repeated side hits cover shallow wall transitions, while
    // side-only hits are fallback candidates for corner approaches.
    add_unique_border_candidate(&mut candidates, forward);
    add_repeated_border_candidate(&mut candidates, retry, forward);
    add_repeated_border_candidate(&mut candidates, retry, left);
    add_repeated_border_candidate(&mut candidates, retry, right);
    add_single_border_candidate(&mut candidates, retry, left);
    add_single_border_candidate(&mut candidates, retry, right);

    candidates
}

/// Returns the blocked border from a probe boundary result.
fn blocked_border_from_boundary(boundary: &ProbeBoundaryResult) -> Option<&BlockedWalkmeshBorder> {
    match boundary {
        ProbeBoundaryResult::Accepted(_) => None,
        ProbeBoundaryResult::Blocked(border) => Some(border),
    }
}

/// Adds a candidate border if it was hit by more than one radius probe.
fn add_repeated_border_candidate<'a>(
    candidates: &mut Vec<&'a BlockedWalkmeshBorder>,
    retry: &RetryProbeResult,
    border: Option<&'a BlockedWalkmeshBorder>,
) {
    let Some(border) = border else {
        return;
    };
    if radius_probe_border_hit_count(retry, border) > 1 {
        add_unique_border_candidate(candidates, Some(border));
    }
}

/// Adds a candidate border if it was hit by exactly one radius probe.
fn add_single_border_candidate<'a>(
    candidates: &mut Vec<&'a BlockedWalkmeshBorder>,
    retry: &RetryProbeResult,
    border: Option<&'a BlockedWalkmeshBorder>,
) {
    let Some(border) = border else {
        return;
    };
    if radius_probe_border_hit_count(retry, border) == 1 {
        add_unique_border_candidate(candidates, Some(border));
    }
}

/// Adds a candidate border when no equivalent border is already present.
fn add_unique_border_candidate<'a>(
    candidates: &mut Vec<&'a BlockedWalkmeshBorder>,
    border: Option<&'a BlockedWalkmeshBorder>,
) {
    let Some(border) = border else {
        return;
    };
    if !candidates
        .iter()
        .any(|candidate| same_blocked_border(candidate, border))
    {
        candidates.push(border);
    }
}

/// Returns how many radius probes hit an equivalent blocked border.
fn radius_probe_border_hit_count(
    retry: &RetryProbeResult,
    border: &BlockedWalkmeshBorder,
) -> usize {
    let mut hit_count = 0;
    if blocked_border_from_boundary(&retry.forward)
        .is_some_and(|candidate| same_blocked_border(candidate, border))
    {
        hit_count += 1;
    }
    if blocked_border_from_boundary(&retry.left)
        .is_some_and(|candidate| same_blocked_border(candidate, border))
    {
        hit_count += 1;
    }
    if blocked_border_from_boundary(&retry.right)
        .is_some_and(|candidate| same_blocked_border(candidate, border))
    {
        hit_count += 1;
    }
    hit_count
}

/// Returns whether two blocked probe edges refer to the same walkmesh border.
fn same_blocked_border(first: &BlockedWalkmeshBorder, second: &BlockedWalkmeshBorder) -> bool {
    let same_direction = first.start.distance_squared(second.start)
        <= BORDER_EQUIVALENCE_EPSILON_SQ
        && first.end.distance_squared(second.end) <= BORDER_EQUIVALENCE_EPSILON_SQ;
    let opposite_direction = first.start.distance_squared(second.end)
        <= BORDER_EQUIVALENCE_EPSILON_SQ
        && first.end.distance_squared(second.start) <= BORDER_EQUIVALENCE_EPSILON_SQ;
    same_direction || opposite_direction
}
