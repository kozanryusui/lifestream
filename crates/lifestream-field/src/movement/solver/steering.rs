//! Raw field-angle steering for failed movement retries.
//!
//! The retry loop rotates failed movement directions by signed raw field-angle
//! steps. This module owns those steering choices and the block metadata derived
//! from the retry probes. It does not decide whether movement succeeds.

use super::{
    probe::{ProbeBoundaryResult, RetryProbeResult},
    BlockedWalkmeshBorder, MovementBlockReason,
};
use bevy::prelude::*;

/// Raw field-angle step used by collision steering.
pub(super) const RAW_STEERING_STEP: i8 = 8;

/// Returns the next raw steering step for a failed retry.
pub(super) fn steering_step_from_retry(
    retry: &RetryProbeResult,
    allow_forward_wall_steering: bool,
) -> Option<i8> {
    let forward_block = blocked_steering_step(&retry.forward);
    let left_block = blocked_steering_step(&retry.left);
    let right_block = blocked_steering_step(&retry.right);
    let forward_entity_step = if retry.forward_entities.is_empty() || forward_block.is_some() {
        None
    } else {
        Some(RAW_STEERING_STEP)
    };
    let left_entity = !retry.left_entities.is_empty();
    let right_entity = !retry.right_entities.is_empty();

    let mut steering_step = None;

    if forward_block.is_none() || left_block.is_some() || right_block.is_some() {
        if forward_entity_step.is_some() && !left_entity && !right_entity {
            steering_step = Some(-RAW_STEERING_STEP);
        }
    } else if allow_forward_wall_steering {
        if let Some(forward_block) = forward_block {
            steering_step = Some(-forward_block);
        }
    }

    if left_block.is_some() && right_block.is_some() {
        if !same_blocked_boundary(&retry.left, &retry.right) {
            return None;
        }
        if allow_forward_wall_steering {
            if let Some(forward_block) = forward_block {
                return Some(-forward_block);
            }
        }
        return None;
    }

    if left_block.is_none() && !left_entity {
        if right_block.is_some() || right_entity {
            steering_step = add_raw_steps(steering_step, RAW_STEERING_STEP);
        }
    } else {
        steering_step = add_raw_steps(steering_step, -RAW_STEERING_STEP);
    }

    steering_step
}

/// Returns whether two blocked boundary results refer to the same walkmesh border.
fn same_blocked_boundary(left: &ProbeBoundaryResult, right: &ProbeBoundaryResult) -> bool {
    let ProbeBoundaryResult::Blocked(left_border) = left else {
        return false;
    };
    let ProbeBoundaryResult::Blocked(right_border) = right else {
        return false;
    };

    same_blocked_border(left_border, right_border)
}

/// Returns whether two blocked probe edges refer to the same walkmesh border.
fn same_blocked_border(left: &BlockedWalkmeshBorder, right: &BlockedWalkmeshBorder) -> bool {
    let same_direction = left.start == right.start && left.end == right.end;
    let opposite_direction = left.start == right.end && left.end == right.start;

    same_direction || opposite_direction
}

/// Returns the block reason for the movement attempt.
pub(super) fn block_reason_from_retry(retry: &RetryProbeResult) -> MovementBlockReason {
    if retry
        .forward_entities
        .first()
        .or_else(|| retry.left_entities.first())
        .or_else(|| retry.right_entities.first())
        .is_some()
    {
        return MovementBlockReason::Entity;
    }

    if !retry.boundaries_clear() {
        return MovementBlockReason::Wall;
    }

    MovementBlockReason::NoProgress
}

/// Returns the first blocked walkmesh border from the retry.
pub(super) fn first_blocked_border(retry: &RetryProbeResult) -> Option<BlockedWalkmeshBorder> {
    [&retry.forward, &retry.left, &retry.right, &retry.center]
        .iter()
        .find_map(|boundary| match boundary {
            ProbeBoundaryResult::Accepted(_) => None,
            ProbeBoundaryResult::Blocked(border) => Some(border.clone()),
        })
}

/// Rotates a flat movement direction by raw field-angle units.
pub(super) fn rotate_flat_direction(direction: &Vec3, raw_angle: i8) -> Option<Vec3> {
    let angle = std::f32::consts::TAU * f32::from(raw_angle) / 256.0;
    let sin_angle = angle.sin();
    let cos_angle = angle.cos();
    Vec3::new(
        direction.x * cos_angle - direction.y * sin_angle,
        direction.x * sin_angle + direction.y * cos_angle,
        0.0,
    )
    .try_normalize()
}

/// Returns the signed steering step from a blocked boundary result.
fn blocked_steering_step(boundary: &ProbeBoundaryResult) -> Option<i8> {
    match boundary {
        ProbeBoundaryResult::Accepted(_) => None,
        ProbeBoundaryResult::Blocked(border) => Some(border.steering_step),
    }
}

/// Adds a steering step to an optional accumulated step.
fn add_raw_steps(current: Option<i8>, step: i8) -> Option<i8> {
    Some(current.unwrap_or(0).saturating_add(step))
}
