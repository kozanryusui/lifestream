//! Probe-based field movement resolution.
//!
//! The field movement solver evaluates the candidate center and three
//! collision-radius probes against the walkmesh triangle graph. The rules are
//! based on the field runtime movement loop: each failed retry rotates the
//! candidate facing by `0x08` field-angle units, then tests again from the
//! frame start position.

use crate::{
    body::FieldBody,
    entity::FieldEntity,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
    movement::model::FieldMovement,
};

use bevy::prelude::*;

mod context;
mod entity;
mod probe;
mod projection;
mod result;
mod slide;
mod steering;

use probe::{evaluate_retry, ProbeBoundaryResult};
use projection::{
    current_walkmesh_triangle, flatten_facing_direction, project_direction_to_walkmesh,
};
use result::build_resolved_movement;
use slide::{accepted_slide_center, slide_has_tangent_component, validated_radius_probe_slide};
use steering::{
    block_reason_from_retry, first_blocked_border, rotate_flat_direction, steering_step_from_retry,
};

pub(in crate::movement) use context::MovementSolverContext;
pub(in crate::movement) use entity::EntityCollisionSource;
pub(in crate::movement) use result::{
    MovementAttemptResult, MovementBlockReason, MovementResolution,
};
/// Minimum non-zero movement distance accepted by the solver.
const MOVEMENT_PROGRESS_EPSILON: f32 = 0.01;

/// Returns a field-world position with X/Y truncated toward zero.
///
/// Walkmesh and entity probe classification works from integer field
/// coordinates. Accepted center movement keeps fractional field-world X/Y.
pub(super) fn truncated_field_xy(position: Vec3) -> Vec3 {
    Vec3::new(position.x.trunc(), position.y.trunc(), position.z)
}

/// Returns a field-world planar position with X/Y truncated toward zero.
pub(super) fn truncated_field_xy_2d(position: Vec2) -> Vec2 {
    Vec2::new(position.x.trunc(), position.y.trunc())
}

/// Whether a scripted coordinate target may accept a steered escape step.
#[derive(Clone, Copy)]
pub(super) enum CoordinateEscape {
    /// Reject candidate directions that do not make progress toward the target.
    Disabled,
    /// Allow the full step after a wall or solid entity blocked the previous retry.
    ///
    /// The step can move sideways or away from the target. A steered detour can
    /// then reach an unreachable-looking target from another side:
    /// - Field `southmk2`, entity 3, script 5 moves Cloud (`SLIDR 34`) to a
    ///   target 17 units from a wall.
    /// - Field `ealin_12`, entity 8, script 9 moves `haha` to a target where the
    ///   forward probe touches `childea`.
    Enabled,
}

/// Target-aware distance limit for movement attempts.
#[derive(Clone)]
pub(in crate::movement) enum MovementTargetLimit {
    /// Allows the solver to consume the caller's requested movement distance.
    Unrestricted,
    /// Caps accepted movement to the closest planar point on a coordinate-target path.
    Coordinate {
        /// Fixed target position in field world XY units.
        target_position: Vec2,
    },
}

/// A blocked walkmesh border reached by a probe.
#[derive(Clone)]
pub(in crate::movement) struct BlockedWalkmeshBorder {
    /// First endpoint of the blocked edge in field world units.
    pub(in crate::movement) start: Vec3,
    /// Second endpoint of the blocked edge in field world units.
    pub(in crate::movement) end: Vec3,
    /// Signed raw field-angle steering step returned by the blocked edge.
    steering_step: i8,
}

/// Resolves a movement request into a moved position or block reason.
pub(in crate::movement) fn resolve_movement_attempt(
    movement: &FieldMovement,
    moving_entity: Entity,
    field_entity: &FieldEntity,
    body: &FieldBody,
    requested_distance: f32,
    entity_collision_sources: &[EntityCollisionSource],
    walkmeshes: &FieldWalkmesh,
    context: MovementSolverContext,
    slip_active: bool,
    target_limit: &MovementTargetLimit,
) -> MovementAttemptResult {
    if requested_distance <= MOVEMENT_PROGRESS_EPSILON
        || movement.direction.length_squared() <= f32::EPSILON
    {
        return MovementAttemptResult::invalid_parameters();
    }

    let Some(current_triangle) = current_walkmesh_triangle(body, walkmeshes) else {
        return MovementAttemptResult::invalid_parameters();
    };

    let Some(initial_direction) =
        project_direction_to_walkmesh(&movement.direction, &current_triangle.triangle)
    else {
        return MovementAttemptResult::invalid_parameters();
    };
    let Some(mut flat_candidate_direction) =
        Vec3::new(movement.direction.x, movement.direction.y, 0.0).try_normalize()
    else {
        return MovementAttemptResult::invalid_parameters();
    };
    let blocked_facing = Some(flatten_facing_direction(
        &initial_direction,
        current_triangle,
    ));
    let movement_start_position = body.position;
    let movement_target_limit = truncated_target_limit(target_limit);

    let mut last_blocked_border = None;
    let mut slide_border = None;
    let mut coordinate_escape = CoordinateEscape::Disabled;
    let mut player_contacts = Vec::new();
    let mut debug_probes = Vec::new();
    let mut final_center_walkmesh_id = None;
    let mut last_candidate_center = None;
    // The left probe of later retries starts where the previous forward probe stopped.
    let mut left_probe_triangle = current_triangle;

    for _ in 0..context.retry_limit(slip_active) {
        let Some(candidate_direction) =
            project_direction_to_walkmesh(&flat_candidate_direction, &current_triangle.triangle)
        else {
            return MovementAttemptResult::blocked(
                last_blocked_border,
                player_contacts,
                blocked_facing,
                final_center_walkmesh_id,
                last_candidate_center,
                debug_probes,
            );
        };

        let Some(candidate_distance) = requested_distance_with_target_limit(
            &movement_start_position,
            &candidate_direction,
            requested_distance,
            &movement_target_limit,
            coordinate_escape,
        ) else {
            return MovementAttemptResult::blocked(
                last_blocked_border,
                player_contacts,
                blocked_facing,
                final_center_walkmesh_id,
                last_candidate_center,
                debug_probes,
            );
        };
        let candidate_center = movement_start_position + candidate_direction * candidate_distance;
        last_candidate_center = Some(candidate_center);
        let retry_result = evaluate_retry(
            moving_entity,
            field_entity,
            current_triangle,
            left_probe_triangle,
            candidate_center,
            flat_candidate_direction,
            entity_collision_sources,
            walkmeshes,
        );
        final_center_walkmesh_id = center_walkmesh_id(&retry_result.center);
        left_probe_triangle =
            projection::walkmesh_triangle_by_id(&retry_result.forward_end, walkmeshes)
                .unwrap_or(current_triangle);
        debug_probes.extend(retry_result.debug_probes.iter().cloned());
        let retry_contacts = if field_entity.player_controlled {
            retry_result.entity_contacts()
        } else {
            Vec::new()
        };
        for retry_contact in retry_contacts.iter() {
            if !player_contacts
                .iter()
                .any(|entity_index| entity_index == retry_contact)
            {
                player_contacts.push(retry_contact.clone());
            }
        }

        if retry_result.accepted() {
            if let ProbeBoundaryResult::Accepted(center) = retry_result.center {
                // A steered retry can pass after rotating around a wall. Refining
                // that accepted move to the remembered wall tangent is only valid
                // when the requested input has a tangent component. Otherwise a
                // perpendicular wall push can alternate between opposite tangents
                // in shallow corners.
                let slide_border_for_refinement = match slide_border.as_ref() {
                    Some(border) if slide_has_tangent_component(border, &initial_direction) => {
                        Some(border)
                    }
                    Some(_) => None,
                    None => None,
                };
                let accepted_slide = context
                    .refines_wall_slides()
                    .then(|| {
                        accepted_slide_center(
                            moving_entity,
                            field_entity,
                            &movement_start_position,
                            current_triangle,
                            candidate_distance,
                            &candidate_direction,
                            slide_border_for_refinement,
                            entity_collision_sources,
                            walkmeshes,
                            &movement_target_limit,
                            &mut debug_probes,
                        )
                    })
                    .flatten();
                let (final_center, final_direction) = if let Some(accepted_slide) = accepted_slide {
                    (accepted_slide.center, accepted_slide.direction)
                } else {
                    (center, candidate_direction)
                };
                let final_triangle =
                    projection::walkmesh_triangle_by_id(&final_center.triangle_id, walkmeshes)
                        .unwrap_or(current_triangle);
                return MovementAttemptResult::moved(
                    build_resolved_movement(
                        final_direction,
                        final_center.position,
                        final_direction,
                        final_triangle,
                    ),
                    player_contacts,
                    debug_probes,
                );
            }
        }

        if context.hard_stops_on_entity_collision() && retry_result.has_entity_collision() {
            let entity_index = retry_contacts
                .first()
                .cloned()
                .unwrap_or_else(|| field_entity.entity_index.clone());
            return MovementAttemptResult::blocked_by_entity(
                entity_index,
                last_blocked_border,
                player_contacts,
                blocked_facing,
                final_center_walkmesh_id,
                last_candidate_center,
                debug_probes,
            );
        }

        let validated_slide = if context.refines_wall_slides() {
            validated_radius_probe_slide(
                moving_entity,
                field_entity,
                &movement_start_position,
                current_triangle,
                requested_distance,
                &initial_direction,
                &retry_result,
                entity_collision_sources,
                walkmeshes,
                &movement_target_limit,
                &mut debug_probes,
            )
        } else {
            None
        };
        if let Some(validated_slide) = validated_slide {
            let final_center = validated_slide.center;
            let final_direction = validated_slide.direction;
            let final_triangle =
                projection::walkmesh_triangle_by_id(&final_center.triangle_id, walkmeshes)
                    .unwrap_or(current_triangle);
            return MovementAttemptResult::moved(
                build_resolved_movement(
                    final_direction,
                    final_center.position,
                    final_direction,
                    final_triangle,
                ),
                player_contacts,
                debug_probes,
            );
        }

        let Some(steering_step) =
            steering_step_from_retry(&retry_result, context.steers_from_forward_wall_block())
        else {
            last_blocked_border = first_blocked_border(&retry_result);
            break;
        };
        let block_reason = block_reason_from_retry(&retry_result);
        last_blocked_border = first_blocked_border(&retry_result);
        if matches!(block_reason, MovementBlockReason::Wall) {
            slide_border = last_blocked_border.clone();
        }
        coordinate_escape = if matches!(block_reason, MovementBlockReason::NoProgress) {
            CoordinateEscape::Disabled
        } else {
            CoordinateEscape::Enabled
        };

        let Some(rotated_direction) =
            rotate_flat_direction(&flat_candidate_direction, steering_step)
        else {
            return MovementAttemptResult::blocked(
                last_blocked_border,
                player_contacts,
                blocked_facing,
                final_center_walkmesh_id,
                last_candidate_center,
                debug_probes,
            );
        };
        flat_candidate_direction = rotated_direction;
    }

    MovementAttemptResult::blocked(
        last_blocked_border,
        player_contacts,
        blocked_facing,
        final_center_walkmesh_id,
        last_candidate_center,
        debug_probes,
    )
}

/// Resolves movement while ignoring walkmesh-border and entity collision.
///
/// This path is used only by field-specific compatibility quirks that clear
/// movement collision results after probe evaluation. It still projects the
/// requested movement onto the current walkmesh plane and applies coordinate
/// target limiting, but it does not test radius probes or solid entities.
pub(in crate::movement) fn resolve_movement_without_collision(
    movement: &FieldMovement,
    body: &FieldBody,
    requested_distance: f32,
    walkmeshes: &FieldWalkmesh,
    target_limit: &MovementTargetLimit,
) -> MovementAttemptResult {
    if requested_distance <= MOVEMENT_PROGRESS_EPSILON
        || movement.direction.length_squared() <= f32::EPSILON
    {
        return MovementAttemptResult::invalid_parameters();
    }

    let Some(current_triangle) = current_walkmesh_triangle(body, walkmeshes) else {
        return MovementAttemptResult::invalid_parameters();
    };
    let Some(candidate_direction) =
        project_direction_to_walkmesh(&movement.direction, &current_triangle.triangle)
    else {
        return MovementAttemptResult::invalid_parameters();
    };

    let movement_start_position = body.position;
    let movement_target_limit = truncated_target_limit(target_limit);
    let Some(candidate_distance) = requested_distance_with_target_limit(
        &movement_start_position,
        &candidate_direction,
        requested_distance,
        &movement_target_limit,
        CoordinateEscape::Disabled,
    ) else {
        return MovementAttemptResult::invalid_parameters();
    };
    let candidate_position = movement_start_position + candidate_direction * candidate_distance;
    let classified_position = truncated_field_xy(candidate_position);
    let Some(candidate_z) =
        current_triangle.project_z_from_xy(classified_position.x, classified_position.y)
    else {
        return MovementAttemptResult::invalid_parameters();
    };
    let resolved_position = Vec3::new(candidate_position.x, candidate_position.y, candidate_z);

    MovementAttemptResult::moved(
        build_resolved_movement(
            candidate_direction,
            resolved_position,
            candidate_direction,
            current_triangle,
        ),
        Vec::new(),
        Vec::new(),
    )
}

/// Returns the walkmesh triangle reached by a center probe, when accepted.
fn center_walkmesh_id(center: &ProbeBoundaryResult) -> Option<WalkmeshID> {
    match center {
        ProbeBoundaryResult::Accepted(center) => Some(center.triangle_id),
        ProbeBoundaryResult::Blocked(_) => None,
    }
}

/// Returns the movement distance that reaches the closest planar point to the coordinate target.
pub(super) fn requested_distance_with_target_limit(
    current_position: &Vec3,
    candidate_direction: &Vec3,
    requested_distance: f32,
    target_limit: &MovementTargetLimit,
    coordinate_escape: CoordinateEscape,
) -> Option<f32> {
    match target_limit {
        MovementTargetLimit::Unrestricted => Some(requested_distance),
        MovementTargetLimit::Coordinate { target_position } => {
            // Candidate directions are slope-projected in field world units.
            // The coordinate target lives in XY, so the closest-point cap
            // solves along the planar component of the accepted direction.
            let planar_direction = Vec2::new(candidate_direction.x, candidate_direction.y);
            let direction_length_squared = planar_direction.length_squared();
            if direction_length_squared <= f32::EPSILON {
                return None;
            }

            let current_planar = Vec2::new(current_position.x, current_position.y);
            let target_delta = *target_position - current_planar;
            let closest_step = target_delta.dot(planar_direction) / direction_length_squared;
            let limited_distance = closest_step.clamp(0.0, requested_distance);
            if limited_distance <= MOVEMENT_PROGRESS_EPSILON {
                return match coordinate_escape {
                    CoordinateEscape::Enabled => Some(requested_distance),
                    CoordinateEscape::Disabled => None,
                };
            }

            Some(limited_distance)
        }
    }
}

/// Returns a movement target limit using truncated field-world X/Y coordinates.
fn truncated_target_limit(target_limit: &MovementTargetLimit) -> MovementTargetLimit {
    match target_limit {
        MovementTargetLimit::Unrestricted => MovementTargetLimit::Unrestricted,
        MovementTargetLimit::Coordinate { target_position } => MovementTargetLimit::Coordinate {
            target_position: truncated_field_xy_2d(*target_position),
        },
    }
}
