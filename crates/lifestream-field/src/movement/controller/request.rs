//! Applies scripted movement requests, pause and cancellation.
//!
//! The controller owns state; these operations run in its ordered fixed phases.

use super::*;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use lifestream_vm_field::{
    EntityCompletionKind, EntityOperationKind, MovementCommand, OperationCommand,
};

/// Applies routed `MoveEntity` commands by attaching runtime controllers to
/// field models. Also clears any delayed animation handoff marker so that
/// back-to-back moves keep locomotion playback continuous.
///
/// When the entity is already within arrival range of the requested target
/// the controller is not attached at all. The VM is notified immediately
/// so the wait condition resolves, and any pre-existing
/// [`FieldMovementAnimationHandoff`] marker is preserved so the
/// saved-loop restoration path can transition out of temporary walk/run
/// playback. This avoids a churn pattern in script loops that repeat an
/// entity-target movement, where a
/// fresh controller would otherwise be attached and immediately complete
/// every VM tick, keeping the animation handoff permanently excluded by
/// its [`Without<FieldMovementController>`] filter.
pub(in crate::movement) fn field_movement_apply_controller(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut move_entity_messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_models: Query<(Entity, &mut FieldEntity, &FieldBody), With<FieldModel>>,
) {
    // Snapshot all field-entity positions and radii so entity targets can be
    // resolved without holding a mutable borrow on the query during the loop.
    let target_snapshot: Vec<(EntityIndex, Vec2, f32)> = field_models
        .iter()
        .map(|(_, fe, body)| {
            (
                fe.entity_index.clone(),
                Vec2::new(body.position.x, body.position.y),
                fe.collision_radius,
            )
        })
        .collect();

    for (entity_index, target, speed, facing_locked, animation_suppressed) in move_entity_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MovementCommand::MoveEntity {
                entity,
                target,
                speed,
                facing_locked,
                animation_suppressed,
            } => Some((entity, target, speed, *facing_locked, *animation_suppressed)),
            _ => None,
        })
    {
        let Some((entity, mut field_entity, body)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok())
        else {
            warn!(
                "Failed to start movement for entity {} because no field entity matches that index",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Movement);
            continue;
        };

        // Build the resolved target alongside the concrete arrival stop
        // distance so the stop distance can be cached on the variant.
        // Entity targets that have disappeared from the field are
        // completed without attaching a controller.
        let (target, target_position, stop_distance) = match target {
            MoveTarget::Position { x, y } => {
                let pos = Vec2::new(*x, *y);
                (
                    FieldMovementTarget::Position(pos),
                    pos,
                    POSITION_TARGET_BASE_EPSILON,
                )
            }
            MoveTarget::Entity {
                entity: target_entity,
                arrival_slack,
            } => {
                let Some((_, target_pos, target_radius)) = target_snapshot
                    .iter()
                    .find(|(idx, _, _)| idx == target_entity)
                else {
                    simulation.complete(entity_index.clone(), EntityCompletionKind::Movement);
                    continue;
                };
                let radius_sum = field_entity.collision_radius + *target_radius;
                let stop = (radius_sum * radius_sum + arrival_slack * arrival_slack).sqrt();
                (
                    FieldMovementTarget::Entity {
                        entity_index: target_entity.clone(),
                        stop_distance: stop,
                    },
                    *target_pos,
                    stop,
                )
            }
        };

        // Entity targets can complete immediately because we leave them at
        // their reached position. Coordinate targets must run through the snap
        // path so the exact-target completion can refresh walkmesh ownership.
        let current_planar = Vec2::new(body.position.x, body.position.y);
        if matches!(target, FieldMovementTarget::Entity { .. })
            && current_planar.distance(target_position) <= stop_distance
        {
            simulation.complete(entity_index.clone(), EntityCompletionKind::Movement);
            continue;
        }

        // The controller owns its own facing lock independently of the
        // script-set facing lock. Both contribute to whether facing is
        // allowed to update during collision sliding.
        field_entity.controller_facing_locked = facing_locked;

        commands
            .entity(entity)
            .remove::<FieldMovementAnimationHandoff>()
            .insert(FieldMovementController {
                entity_index: entity_index.clone(),
                target,
                speed: *speed,
                paused: false,
                animation_suppressed,
            });
    }
}

/// Cancels active scripted movement controllers due to VM priority preemption.
pub(in crate::movement) fn field_movement_cancel_controller(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut cancel_messages: MessageReader<FieldScript<OperationCommand>>,
    mut animation_requests: MessageWriter<FieldMovementAnimationPlayMessage>,
    mut controlled_models: Query<
        (Entity, &mut FieldEntity, &FieldMovementController),
        With<FieldModel>,
    >,
) {
    for entity_index in cancel_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            OperationCommand::CancelEntityOperation {
                entity,
                kind: EntityOperationKind::Movement,
            } => Some(entity),
            _ => None,
        })
    {
        let Some((entity, mut field_entity, controller)) = simulation
            .entity(entity_index)
            .and_then(|entity| controlled_models.get_mut(entity).ok())
        else {
            continue;
        };

        field_entity.controller_facing_locked = false;
        let mut entity_commands = commands.entity(entity);
        entity_commands
            .remove::<FieldMovement>()
            .remove::<FieldMovementController>();
        if !controller.animation_suppressed {
            animation_requests.write(FieldMovementAnimationPlayMessage {
                entity_index: controller.entity_index.clone(),
                animation: FieldAnimation::Idle,
                speed: FIELD_MOVEMENT_ANIMATION_SPEED,
                replay_policy: FieldAnimationReplayPolicy::KeepIfAlreadyPlaying,
            });
        }
    }
}

/// Handles pause and resume messages for movement controllers.
///
/// When paused, removes the active movement intent so the entity stops
/// in place and requests the idle animation. When resumed, clears the
/// pause flag so the drive system picks it up on the next frame.
pub(in crate::movement) fn field_movement_apply_pause(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut pause_messages: MessageReader<FieldScript<MovementCommand>>,
    mut animation_requests: MessageWriter<FieldMovementAnimationPlayMessage>,
    mut controlled_models: Query<(Entity, &mut FieldMovementController), With<FieldModel>>,
) {
    for (entity_index, paused) in
        pause_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::PauseMovement { entity } => Some((entity, true)),
                MovementCommand::ResumeMovement { entity } => Some((entity, false)),
                _ => None,
            })
    {
        let Some((entity, mut controller)) = simulation
            .entity(entity_index)
            .and_then(|entity| controlled_models.get_mut(entity).ok())
        else {
            continue;
        };

        if paused && !controller.paused {
            controller.paused = true;
            commands.entity(entity).remove::<FieldMovement>();
            animation_requests.write(FieldMovementAnimationPlayMessage {
                entity_index: controller.entity_index.clone(),
                animation: FieldAnimation::Idle,
                speed: FIELD_MOVEMENT_ANIMATION_SPEED,
                replay_policy: FieldAnimationReplayPolicy::KeepIfAlreadyPlaying,
            });
        } else if !paused && controller.paused {
            controller.paused = false;
        }
    }
}
