//! Finalizes scripted movement and releases its waiting caller.
//!
//! The controller owns state; these operations run in its ordered fixed phases.

use super::*;
use crate::simulation::FieldSimulation;
use lifestream_vm_field::EntityCompletionKind;

/// Completes controllers once the mover is close enough to the target.
pub(in crate::movement) fn field_movement_complete_controllers(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut model_queries: ParamSet<(
        Query<
            (
                Entity,
                &mut FieldBody,
                &mut FieldMovementController,
                &mut FieldEntity,
            ),
            With<FieldModel>,
        >,
        Query<(&FieldEntity, &FieldBody), With<FieldModel>>,
    )>,
) {
    // Snapshot all field entities so dynamic entity targets can be resolved
    // without a second simultaneous query on `FieldEntity`.
    let target_snapshot: Vec<(EntityIndex, Vec2)> = model_queries
        .p1()
        .iter()
        .map(|(fe, body)| {
            (
                fe.entity_index.clone(),
                Vec2::new(body.position.x, body.position.y),
            )
        })
        .collect();

    for (entity, mut body, mut controller, mut field_entity) in model_queries.p0().iter_mut() {
        // A paused controller does not complete.
        if controller.paused {
            continue;
        }

        let planar_position = Vec2::new(body.position.x, body.position.y);

        let (target_position, stop_distance) = match &controller.target {
            FieldMovementTarget::Position(pos) => (*pos, 0.0),
            FieldMovementTarget::Entity {
                entity_index,
                stop_distance,
            } => {
                let Some((_, target_pos)) = target_snapshot
                    .iter()
                    .find(|(index, _)| index == entity_index)
                else {
                    complete_movement(
                        &mut commands,
                        &mut simulation,
                        entity,
                        &mut controller,
                        &mut field_entity,
                    );
                    continue;
                };
                (*target_pos, *stop_distance)
            }
        };

        match &controller.target {
            FieldMovementTarget::Position(_) => {
                if !coordinate_target_reached(
                    planar_position,
                    target_position,
                    movement_controller_speed(&controller.speed, &field_entity),
                ) {
                    continue;
                }

                // The snap keeps the facing of the last movement step. A move
                // that arrives before its first step does not turn: field
                // `nvmkin32`, entity `cl2`, script 3 keeps facing up.
                // The snap sets X and Y only. Z and the triangle stay from the last
                // movement step, which follows walkmesh adjacency: field
                // `datiao_6`, entity 12, script 5 targets a point just outside
                // its floor, above an unconnected lower floor.
                body.position.x = target_position.x;
                body.position.y = target_position.y;
            }
            FieldMovementTarget::Entity { .. } => {
                if planar_position.distance(target_position) > stop_distance {
                    continue;
                }
            }
        }

        complete_movement(
            &mut commands,
            &mut simulation,
            entity,
            &mut controller,
            &mut field_entity,
        );
    }
}

/// Returns whether a coordinate-target move should complete this frame.
///
/// Snap moving entities to target if
/// `distance^2 < (movement_speed / 30)^2 || distance^2 < 2^2`.
/// The distance check uses field coordinates rounded down to whole units, the
/// integer part of the fixed-point position. Rounding toward zero instead keeps
/// field `games`, entity `cait`, script 5 one unit short of its target at
/// negative Y, and the move never completes.
pub(super) fn coordinate_target_reached(
    planar_position: Vec2,
    target_position: Vec2,
    movement_speed: f32,
) -> bool {
    let checked_position = planar_position.floor();
    let distance_squared = checked_position.distance_squared(target_position);
    let base_distance = POSITION_TARGET_BASE_EPSILON;
    if distance_squared < base_distance * base_distance {
        return true;
    }

    let frame_distance = movement_speed / FIELD_MOVEMENT_TICKS_PER_SECOND;
    distance_squared < frame_distance * frame_distance
}

/// Shared completion logic for scripted movement controllers.
///
/// Runs after the VM tick before the next movement step so the completed
/// controller writes completion for the following VM tick. The removal applies
/// at the sync point after the completion system, before the drive system
/// reads the controller.
pub(super) fn complete_movement(
    commands: &mut Commands,
    simulation: &mut FieldSimulation,
    entity: Entity,
    controller: &mut FieldMovementController,
    field_entity: &mut FieldEntity,
) {
    // Release the controller-side facing lock. The script-set facing lock
    // is on a separate flag and is not affected here.
    field_entity.controller_facing_locked = false;

    simulation.complete(
        controller.entity_index.clone(),
        EntityCompletionKind::Movement,
    );
    let mut entity_commands = commands.entity(entity);
    entity_commands
        .remove::<FieldMovement>()
        .remove::<FieldMovementController>();
    if !controller.animation_suppressed {
        // Script movement animation selection changes active playback only. The
        // saved loop remains owned by the script's default animation, so completion can restore the previous animation loop.
        entity_commands.insert(FieldMovementAnimationHandoff {
            remaining_ticks: FIELD_MOVEMENT_ANIMATION_HANDOFF_TICKS,
        });
    }
}
