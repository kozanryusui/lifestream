//! Prepares linear and rising actor movement from action-relative target placement.
//!
//! Scheduling samples target bounds, approach facing and size. The existing
//! placement clock applies the resulting displacement under invocation ownership.
//! Sprite, motion and camera clocks remain with their presentation owners.

use super::{PlacementDelta, PlacementTrack};
use crate::actor::placement::{PlacementData, PlacementDataReadOnlyItem};
use crate::{
    actor::{
        placement::{ActorExtent, ActorRole},
        program::ProgramId,
    },
    catalog::BATTLE_SCALE,
    presentation::action::{PlaybackBindings, PlaybackSubject},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_fixed::Angle;
use lifestream_formats::battle::ActorMovement;

/// Schedules linear approach requests using the action's current target bindings.
///
/// Native distances convert to battle world units before scale application.
/// Individual approaches use target approach facing and extent. Group approaches
/// use horizontal bounds and mean base yaw, extent and scale. Party and group
/// movement retain current Y; an enemy approaching an individual follows scaled Y.
/// Mask-center movement replaces the center with twice the horizontal mask center
/// and uses no stream distance.
/// Hops replace the height with a per-update table selected by mode.
/// Rises wait one update, add the stream's native height step for the rise
/// duration, wait one update, then move horizontally over the return duration
/// while descending to the stream's native landing height scaled by the target.
/// Arcs wait one update, approach while climbing to the stream's native peak
/// height, wait one update, then descend in place to the landing height.
/// The stream height operand has no effect on this trajectory family. Zero duration
/// fails before track creation. Placement values must be finite.
pub(crate) fn schedule(
    commands: &mut Commands,
    owner: &ProgramId,
    operation: &ActorMovement,
    bindings: &PlaybackBindings,
    placements: &Query<PlacementData>,
    extents: &Query<&ActorExtent>,
) -> Result<bool> {
    let (delay, distance, duration) = match operation {
        // The size form supplies its height from the actor; linear movement ignores height.
        ActorMovement::MoveTarget {
            distance, duration, ..
        }
        | ActorMovement::MoveTargetSize { distance, duration } => (0, *distance, *duration),
        ActorMovement::MoveTargetOffset {
            delay,
            distance,
            duration,
            ..
        } => (*delay, *distance, *duration),
        ActorMovement::MoveTargetSteps { distance, mode } => {
            let heights = HOP_HEIGHTS
                .get(usize::from(*mode))
                .context("target hop mode exceeds its table")?;
            (0, *distance, heights.len() as u8)
        }
        ActorMovement::MoveMaskCenter { duration } => (0, 0, *duration),
        ActorMovement::MoveTargetRise {
            distance,
            return_duration,
            ..
        } => (1, *distance, *return_duration),
        ActorMovement::MoveTargetArc {
            distance,
            outward_duration,
            ..
        } => (1, *distance, *outward_duration),
        _ => return Ok(false),
    };
    ensure!(duration != 0, "target movement duration is zero");
    let PlacementDataReadOnlyItem {
        role,
        samples: pose,
        ..
    } = placements
        .get(owner.actor)
        .context("moving actor placement is absent")?;
    let origin = pose.current.translation;
    let actor_scale = pose.current.scale.x;
    let (center, heading, extent, target_scale, target_y, stationary) = match bindings.subject {
        PlaybackSubject::Actor(target) => {
            let PlacementDataReadOnlyItem {
                facing: approach,
                samples: target_pose,
                ..
            } = placements
                .get(target)
                .context("approach target placement is absent")?;
            let extent = extents
                .get(target)
                .context("approach target extent is absent")?;
            (
                target_pose.current.translation,
                approach.rotation,
                extent.distance,
                target_pose.current.scale.x,
                target_pose.current.translation.y,
                target == owner.actor,
            )
        }
        PlaybackSubject::Group => {
            ensure!(
                !bindings.targets.is_empty(),
                "target movement group is empty"
            );
            let mut minimum = Vec3::splat(f32::INFINITY);
            let mut maximum = Vec3::splat(f32::NEG_INFINITY);
            // Native yaw units, each wrapped to 0..0x1000 before the integer
            // mean as in the original; a mean of float radians around the
            // +PI/-PI seam turns enemies that face the party by half a turn.
            let mut yaw = 0;
            let mut extent = 0.0;
            let mut scale = 0.0;
            for target in &bindings.targets {
                let PlacementDataReadOnlyItem {
                    home,
                    samples: target_pose,
                    ..
                } = placements
                    .get(*target)
                    .context("approach group placement is absent")?;
                minimum = minimum.min(target_pose.current.translation);
                maximum = maximum.max(target_pose.current.translation);
                let (angle, _, _) = home.facing.to_euler(EulerRot::YXZ);
                yaw += Angle(Angle::units_from_radians(angle).round() as i32)
                    .masked()
                    .0;
                extent += extents
                    .get(*target)
                    .context("approach group extent is absent")?
                    .distance;
                scale += target_pose.current.scale.x;
            }
            let count = bindings.targets.len() as f32;
            let mut center = (minimum + maximum) * 0.5;
            center.y = 0.0;
            (
                center,
                Quat::from_rotation_y(Angle(yaw / bindings.targets.len().max(1) as i32).radians()),
                extent / count,
                scale / count,
                0.0,
                false,
            )
        }
    };
    let center = if matches!(operation, ActorMovement::MoveMaskCenter { .. }) {
        ensure!(
            !bindings.targets.is_empty(),
            "mask-center movement has no targets"
        );
        let mut minimum = Vec3::splat(f32::INFINITY);
        let mut maximum = Vec3::splat(f32::NEG_INFINITY);
        for target in &bindings.targets {
            let PlacementDataReadOnlyItem {
                samples: target_pose,
                ..
            } = placements
                .get(*target)
                .context("mask-center placement is absent")?;
            minimum = minimum.min(target_pose.current.translation);
            maximum = maximum.max(target_pose.current.translation);
        }
        // The destination doubles the horizontal mask center, so the actor passes through it.
        let doubled = minimum + maximum;
        Vec3::new(doubled.x, 0.0, doubled.z)
    } else {
        center
    };
    let offset = f32::from(distance) * BATTLE_SCALE * actor_scale + extent * target_scale;
    let destination = center + heading * Vec3::Z * offset;
    let mut delta = (destination - origin) / f32::from(duration);
    delta.y = if matches!(role, ActorRole::Enemy)
        && matches!(bindings.subject, PlaybackSubject::Actor(_))
    {
        (target_y * target_scale - origin.y * actor_scale) / f32::from(duration)
    } else {
        0.0
    };
    if stationary {
        delta.x = 0.0;
        delta.z = 0.0;
    }
    ensure!(
        delta.is_finite(),
        "target movement displacement is non-finite"
    );
    let (remaining, delta) = match operation {
        // The hop follows its height table instead of the target's height.
        ActorMovement::MoveTargetSteps { mode, .. } => (
            duration,
            PlacementDelta::Hop {
                step: Vec3::new(delta.x, 0.0, delta.z),
                heights: HOP_HEIGHTS
                    .get(usize::from(*mode))
                    .context("target hop mode exceeds its table")?,
                elapsed: 0,
            },
        ),
        // Native Y points down; Bevy Y = -native Y at battle scale.
        ActorMovement::MoveTargetRise {
            outward_height,
            return_height,
            outward_duration,
            ..
        } => (
            // Rising updates, the transition update, then the descending updates.
            outward_duration
                .checked_add(duration)
                .and_then(|updates| updates.checked_add(1))
                .context("rising movement exceeds the update range")?,
            PlacementDelta::Rise {
                rise: Vec3::Y * (-f32::from(*outward_height) * BATTLE_SCALE),
                rising: *outward_duration,
                step: Vec3::new(delta.x, 0.0, delta.z),
                floor: -f32::from(*return_height) * BATTLE_SCALE,
                target_scale,
                descending: duration,
                descent: None,
            },
        ),
        // The arc climbs to the peak height while it approaches, then descends in place.
        ActorMovement::MoveTargetArc {
            outward_height,
            return_height,
            return_duration,
            ..
        } => {
            ensure!(*return_duration != 0, "arc descent duration is zero");
            let peak = -f32::from(*outward_height) * BATTLE_SCALE;
            (
                // Climbing updates, the transition update, then the descending updates.
                duration
                    .checked_add(*return_duration)
                    .and_then(|updates| updates.checked_add(1))
                    .context("arc movement exceeds the update range")?,
                PlacementDelta::Rise {
                    rise: Vec3::new(delta.x, (peak - origin.y) / f32::from(duration), delta.z),
                    rising: duration,
                    step: Vec3::ZERO,
                    floor: -f32::from(*return_height) * BATTLE_SCALE,
                    target_scale,
                    descending: *return_duration,
                    descent: None,
                },
            )
        }
        _ => (duration, PlacementDelta::Translation { step: delta }),
    };
    commands.spawn((
        PlacementTrack {
            owner: *owner,
            delay,
            remaining,
            delta,
        },
        ChildOf(owner.actor),
    ));
    Ok(true)
}

/// Native Y steps per update for target hops by mode; each row sums to zero.
///
/// Modes 0..=3 last five updates and modes 4..=7 eight updates.
const HOP_HEIGHTS: [&[i16]; 8] = [
    &[-50, -100, 0, 100, 50],
    &[-100, -200, 0, 200, 100],
    &[-200, -300, 0, 300, 200],
    &[-300, -500, 0, 500, 300],
    &[-50, -50, -50, -25, 25, 50, 50, 50],
    &[-100, -100, -100, -50, 50, 100, 100, 100],
    &[-150, -150, -150, -75, 75, 150, 150, 150],
    &[-200, -200, -200, -100, 100, 200, 200, 200],
];
