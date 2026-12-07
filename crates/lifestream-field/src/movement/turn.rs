//! Scripted turn runtime for field models.
//!
//! VM movement commands attach [`FieldMovementTurn`] during fixed command apply.
//! The fixed simulation steps the facing a frame per tick, in the original
//! order: a turn of `D` frames shows its start angle in the request tick, its
//! target `D` ticks later, and reports completion in that tick, so the script
//! resumes a tick later. Render updates interpolate the facing between the
//! last two ticks.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{body::FieldBody, entity::FieldEntity, movement::rotation::FieldRotationQuatExt};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCompletionKind, FieldRotation, InterpolationCurve, MovementCommand, TurnSide,
};
use log::warn;

use std::f32::consts::TAU;

/// Runtime turn state stored on a field model while a scripted turn is active.
///
/// The fixed step owns the facing; the component stays one tick after
/// completion so render updates can interpolate the last step.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldMovementTurn {
    /// Facing angle at turn start, in radians.
    start_angle: f32,
    /// Signed angle from the start to the target along the turn side, in radians.
    delta: f32,
    /// The progress curve used during the turn.
    motion: InterpolationCurve,
    /// Frames already stepped.
    step: u16,
    /// Total turn duration in frames.
    duration: u16,
    /// Whether the turn reached its target and reported completion.
    finished: bool,
}

/// Applies routed turn requests to field models.
///
/// The turn starts from the current facing of the [`FieldBody`].
pub(super) fn field_movement_apply_turn(
    mut simulation: ResMut<FieldSimulation>,
    mut turn_messages: MessageReader<FieldScript<MovementCommand>>,
    mut commands: Commands,
    field_models: Query<&FieldBody, With<FieldEntity>>,
) {
    for (entity_index, direction, turn_side, duration, motion) in
        turn_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::TurnEntity {
                    entity,
                    direction,
                    turn_side,
                    duration,
                    motion,
                } => Some((entity, direction, turn_side, duration, motion)),
                _ => None,
            })
    {
        let Some((entity, rotation)) = simulation.entity(entity_index).and_then(|entity| {
            let body = field_models.get(entity).ok()?;
            Some((entity, body.facing))
        }) else {
            warn!(
                "Failed to start turn for entity {} because no field model matches that index",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Turn);
            continue;
        };

        let start_angle = planar_angle_from_quat(&rotation);
        let delta = match turn_side {
            // The original subtracts the facing byte from the 16-bit target, so
            // the turn can cover several full turns.
            TurnSide::Unwrapped(target) => {
                let facing = FieldRotation::from_quat(&rotation);
                (f32::from(*target) - f32::from(facing.raw())) * TAU / 256.0
            }
            // The original picks the closest side from raw facing bytes and keeps
            // the raw sign at exactly half a turn, so two turns between opposite
            // directions sweep back over the same half circle.
            TurnSide::Closest => {
                let facing = FieldRotation::from_quat(&rotation);
                let mut difference = i32::from(direction.raw()) - i32::from(facing.raw());
                if difference > 0x80 {
                    difference -= 0x100;
                } else if difference < -0x80 {
                    difference += 0x100;
                }
                difference as f32 * TAU / 256.0
            }
            turn_side => signed_turn_delta(
                start_angle,
                planar_angle_from_quat(&direction.to_quat()),
                turn_side,
            ),
        };
        commands.entity(entity).insert(FieldMovementTurn {
            start_angle,
            delta,
            motion: *motion,
            step: 0,
            duration: duration.0,
            finished: false,
        });
    }
}

/// Steps active scripted turns by a frame during fixed simulation.
///
/// Runs after the VM tick and its command apply. A turn at step `D` writes
/// its target and reports completion with the final direction; the VM pulls
/// it at the next tick. Finished turns are removed a tick later.
pub(super) fn field_movement_step_turns(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut field_models: Query<(Entity, &FieldEntity, &mut FieldBody, &mut FieldMovementTurn)>,
) {
    for (entity, field_entity, mut body, mut turn) in field_models.iter_mut() {
        if turn.finished {
            commands.entity(entity).remove::<FieldMovementTurn>();
            continue;
        }

        let fraction = if turn.duration == 0 {
            1.0
        } else {
            f32::from(turn.step) / f32::from(turn.duration)
        };
        let angle = (turn.start_angle + turn.delta * turn.motion.ease(fraction)).rem_euclid(TAU);
        let rotation = Quat::from_rotation_z(angle);
        body.facing = rotation;
        body.input_facing = None;

        if turn.step >= turn.duration {
            turn.finished = true;
            simulation.complete(
                field_entity.entity_index.clone(),
                EntityCompletionKind::Turn,
            );
        } else {
            turn.step += 1;
        }
    }
}

/// Returns the planar Z rotation angle in radians from a Bevy rotation.
fn planar_angle_from_quat(rotation: &Quat) -> f32 {
    let (_, _, angle) = rotation.to_euler(EulerRot::XYZ);
    angle.rem_euclid(TAU)
}

/// Returns the signed target-angle delta in radians for a turn policy.
fn signed_turn_delta(current_angle: f32, target_angle: f32, turn_side: &TurnSide) -> f32 {
    let counter_clockwise = (target_angle - current_angle).rem_euclid(TAU);
    let clockwise = if counter_clockwise <= f32::EPSILON {
        0.0
    } else {
        counter_clockwise - TAU
    };

    match turn_side {
        // Unwrapped and closest turns compute their delta from the facing bytes instead.
        TurnSide::Clockwise | TurnSide::Unwrapped(_) | TurnSide::Closest => clockwise,
        TurnSide::CounterClockwise => counter_clockwise,
    }
}
