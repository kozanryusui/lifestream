//! Advances invocation-owned actor movement on the fixed battle clock.
//!
//! Instruction execution schedules additive translation or facing tracks.
//! Tracks run after instruction and motion execution, including their birth tick.
//! Stream replacement invalidates their owner before they can change placement.
//! Actor transform samples supply interpolation to presentation.

use super::{
    placement::ActorHome,
    program::{ActorProgram, ProgramId, ProgramState},
};
use lifestream_fixed::Angle;

use crate::{catalog::BATTLE_SCALE, presentation::TransformSamples};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use lifestream_formats::{battle::ActorMovement, BattleLayout};
use std::f32::consts::PI;

mod target;

pub(crate) use target::schedule as schedule_target;

/// Retains scheduled placement work until completion or invocation replacement.
#[derive(Component)]
pub(crate) struct PlacementTrack {
    /// Invocation identity supplied by the scheduling actor.
    pub owner: ProgramId,
    /// Initial battle frames consumed before applying the first delta.
    delay: u8,
    /// Remaining 15 Hz active updates, nonzero while the task is present.
    remaining: u8,
    /// Increment applied to the actor's current displayed pose each active update.
    delta: PlacementDelta,
}

/// Selects the coordinate changed by a placement track.
enum PlacementDelta {
    /// Adds a displacement in Bevy battle world units per battle frame.
    Translation {
        /// Stream-derived displacement in Bevy battle world axes per update.
        step: Vec3,
    },
    /// Adds a horizontal displacement and a per-update native height step.
    Hop {
        /// Displacement in Bevy battle world units per update; Y stays zero.
        step: Vec3,
        /// Native Y steps per update; native -Y is Bevy +Y.
        heights: &'static [i16],
        /// Updates applied so far, indexing [`PlacementDelta::Hop::heights`].
        elapsed: usize,
    },
    /// Rises for a number of updates, then descends to a height.
    ///
    /// One update between the phases applies no delta and samples the descent step.
    Rise {
        /// Displacement in Bevy battle world units per rising update.
        rise: Vec3,
        /// Rising updates left before the transition update.
        rising: u8,
        /// Horizontal displacement in Bevy battle world units per descending update; Y stays zero.
        step: Vec3,
        /// Landing height in Bevy battle world units, reached when the target scale is one.
        floor: f32,
        /// Target model scale applied to the remaining descent.
        target_scale: f32,
        /// Descending updates, nonzero.
        descending: u8,
        /// Height change per descending update, sampled at the transition update.
        descent: Option<f32>,
    },
    /// Adds displayed facing around Bevy Y.
    Facing {
        /// Stream-derived angle in radians per battle frame.
        step: f32,
    },
}

/// Marks the scene root after the first arrangement movement plays its run sound.
///
/// The sound plays once per battle; the marker stays until scene teardown.
#[derive(Component)]
pub(crate) struct ArrangementRunSound;

/// Schedules supported movement requests without changing their current pose.
///
/// Returns whether the request belongs to this scheduler. A zero-length horizontal
/// request does no work; duration divisions reject zero. Native XYZ maps to Bevy
/// (x, -y, -z) at battle scale. In a pincer layout, arrangement movement also
/// sets displayed facing: a half turn when `first_side_cleared` reports that no
/// enemy remains on the first outer side, otherwise the zero facing.
pub(crate) fn schedule(
    commands: &mut Commands,
    owner: &ProgramId,
    operation: &ActorMovement,
    layout: &BattleLayout,
    first_side_cleared: bool,
    home: &ActorHome,
    pose: &mut TransformSamples,
) -> Result<bool> {
    let (delay, remaining, delta) = match operation {
        ActorMovement::MoveArrangementX { distance, duration } => {
            // The distance is a native Z delta per update. Back attacks reverse it, and
            // side layouts reverse it for actors whose home facing is nonzero.
            let toward = match layout {
                BattleLayout::BackAttack => false,
                BattleLayout::SideAttack
                | BattleLayout::PincerAttack2
                | BattleLayout::SideAttack2
                | BattleLayout::SideAttack3 => home.facing.angle_between(Quat::IDENTITY) < 1e-3,
                BattleLayout::PincerAttack => {
                    // Raw facing 0x800 is a half turn around Bevy Y.
                    pose.current.rotation = if first_side_cleared {
                        Quat::from_rotation_y(PI)
                    } else {
                        Quat::IDENTITY
                    };
                    !first_side_cleared
                }
                _ => true,
            };
            let distance = if toward {
                f32::from(*distance)
            } else {
                -f32::from(*distance)
            };
            (
                0,
                *duration,
                PlacementDelta::Translation {
                    step: Vec3::new(0.0, 0.0, -distance * BATTLE_SCALE),
                },
            )
        }
        ActorMovement::MoveXZ { x, z, duration } => (
            0,
            *duration,
            PlacementDelta::Translation {
                // These operands are per-update deltas and retain their magnitude for the duration.
                step: Vec3::new(f32::from(*x), 0.0, -f32::from(*z)) * BATTLE_SCALE,
            },
        ),
        ActorMovement::MoveY { distance, duration } => {
            ensure!(*duration != 0, "vertical movement duration is zero");
            (
                0,
                *duration,
                PlacementDelta::Translation {
                    step: Vec3::Y * (-f32::from(*distance) * BATTLE_SCALE / f32::from(*duration)),
                },
            )
        }
        ActorMovement::ReturnHome { delay, duration } => {
            ensure!(*duration != 0, "home movement duration is zero");
            (
                *delay,
                *duration,
                PlacementDelta::Translation {
                    step: (home.position - pose.current.translation) / f32::from(*duration),
                },
            )
        }
        ActorMovement::Turn {
            start,
            end,
            duration,
        } => {
            ensure!(*duration != 0, "facing movement duration is zero");
            // The start operand defines the delta; displayed facing remains the initial pose.
            let difference = i32::from(*end as i16) - i32::from(*start as i16);
            (
                0,
                *duration,
                PlacementDelta::Facing {
                    step: -(difference as f32) * Angle::RADIANS_PER_UNIT / f32::from(*duration),
                },
            )
        }
        _ => return Ok(false),
    };
    if remaining == 0 {
        return Ok(true);
    }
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

/// Advances placement tracks after instruction and motion execution in [`FixedUpdate`].
///
/// Delay updates apply no delta. Completion removes the track after its last
/// active update. Stale or faulted invocations are removed before pose mutation.
pub(crate) fn advance(
    mut commands: Commands,
    mut tracks: Query<(Entity, &mut PlacementTrack)>,
    mut actors: Query<(&ActorProgram, &ProgramState, &mut TransformSamples)>,
) {
    for (entity, mut track) in &mut tracks {
        let Ok((program, state, mut pose)) = actors.get_mut(track.owner.actor) else {
            commands.entity(entity).despawn();
            continue;
        };
        if program.id != track.owner || matches!(state, ProgramState::Fault { .. }) {
            commands.entity(entity).despawn();
            continue;
        }
        if track.delay != 0 {
            track.delay -= 1;
            continue;
        }
        match &mut track.delta {
            PlacementDelta::Translation { step } => pose.current.translation += *step,
            PlacementDelta::Hop {
                step,
                heights,
                elapsed,
            } => {
                let height = heights.get(*elapsed).copied().unwrap_or(0);
                // Native Y points down, so a negative step raises the actor.
                pose.current.translation += *step + Vec3::Y * (-f32::from(height) * BATTLE_SCALE);
                *elapsed += 1;
            }
            PlacementDelta::Rise {
                rise,
                rising,
                step,
                floor,
                target_scale,
                descending,
                descent,
            } => {
                if *rising != 0 {
                    pose.current.translation += *rise;
                    *rising -= 1;
                } else if let Some(descent) = descent {
                    pose.current.translation += *step - Vec3::Y * *descent;
                } else {
                    *descent = Some(
                        (pose.current.translation.y - *floor) * *target_scale
                            / f32::from(*descending),
                    );
                }
            }
            PlacementDelta::Facing { step } => {
                pose.current.rotation = Quat::from_rotation_y(*step) * pose.current.rotation;
            }
        }
        track.remaining -= 1;
        if track.remaining == 0 {
            commands.entity(entity).despawn();
        }
    }
}
