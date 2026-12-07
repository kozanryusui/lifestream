//! Shared line-segment math for field trigger systems.
//!
//! Field map triggers and VM-authored line entities both use the same
//! segment projection, side-crossing, and facing checks. This module keeps
//! those helpers together so the two trigger families cannot drift apart.

use bevy::prelude::*;

use std::f32::consts::{PI, TAU};

/// Maximum angle between player facing and the nearest point on a trigger line.
///
/// FF7 uses `0x40` in its 256-unit angle space, which is one quarter turn.
const TRIGGER_FACING_THRESHOLD: f32 = PI / 2.0;

/// Returns the squared distance and closest point of `point` on a trigger line,
/// or [`None`] when the closest point falls outside the line's X/Y bounds.
///
/// The projection runs in whole field units with 32-bit wrapping integers, as the
/// original does: the point truncates toward negative infinity, the line
/// parameter is `((start - point) . (end - start) * -256) / |end - start|^2` in
/// 1/256 steps, and the closest point is `(t * (end - start) >> 8) + start`.
/// Only X and Y are checked against the line's ends; Z is not. A player with
/// radius 1 is therefore near a line only when the snapped closest point equals
/// its truncated position, which keeps field `las0_5`'s scripted walks from
/// touching its jump lines. Degenerate lines use their start point so malformed
/// data cannot divide by zero.
pub(super) fn point_to_segment_sq_and_closest(
    start: Vec3,
    end: Vec3,
    point: Vec3,
) -> Option<(f32, Vec3)> {
    let a = start.round().as_ivec3();
    let b = end.round().as_ivec3();
    let p = point.floor().as_ivec3();
    let dot = |u: IVec3, v: IVec3| {
        u.x.wrapping_mul(v.x)
            .wrapping_add(u.y.wrapping_mul(v.y))
            .wrapping_add(u.z.wrapping_mul(v.z))
    };
    let line = b.wrapping_sub(a);
    let denom = dot(line, line);
    if denom == 0 {
        let distance = p.wrapping_sub(a);
        return Some((dot(distance, distance) as f32, start));
    }
    let t = dot(a.wrapping_sub(p), line)
        .wrapping_mul(-0x100)
        .wrapping_div(denom);
    let step =
        |axis_start: i32, axis_line: i32| (t.wrapping_mul(axis_line) >> 8).wrapping_add(axis_start);
    let closest = IVec3::new(step(a.x, line.x), step(a.y, line.y), step(a.z, line.z));
    let within = |low: i32, high: i32, value: i32| (low.min(high)..=low.max(high)).contains(&value);
    if !within(a.x, b.x, closest.x) || !within(a.y, b.y, closest.y) {
        return None;
    }
    let distance = closest.wrapping_sub(p);
    Some((dot(distance, distance) as f32, closest.as_vec3()))
}

/// Returns the 2D cross-product value for line-side tests in the X/Y plane.
pub(super) fn cross_value_2d(start: Vec3, end: Vec3, point: Vec3) -> f32 {
    let line_vector = end - start;
    let point_vector = point - start;
    line_vector.x * point_vector.y - line_vector.y * point_vector.x
}

/// Returns whether two cross-product values cross the line-side boundary.
pub(super) fn crosses_line_side(previous: f32, current: f32) -> bool {
    (current >= 0.0 && previous < 0.0)
        || (previous >= 0.0 && current < 0.0)
        || (current > 0.0 && previous <= 0.0)
        || (previous > 0.0 && current <= 0.0)
}

/// Returns whether the player is aligned with a trigger line's closest point.
pub(super) fn is_aligned_with_closest_point(
    player_position: Vec3,
    closest_point: Vec3,
    player_facing_angle: Option<f32>,
) -> bool {
    let delta = closest_point - player_position;
    let delta_len_sq = delta.x * delta.x + delta.y * delta.y;

    if delta_len_sq < f32::EPSILON {
        return true;
    }

    let Some(player_facing_angle) = player_facing_angle else {
        return false;
    };

    let bearing = delta.y.atan2(delta.x);
    let angle_diff = (player_facing_angle - bearing).rem_euclid(TAU);
    let angle_diff = if angle_diff > PI {
        TAU - angle_diff
    } else {
        angle_diff
    };

    angle_diff <= TRIGGER_FACING_THRESHOLD
}
