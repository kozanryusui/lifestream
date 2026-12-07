//! Advances scripted movement and selects locomotion animation.
//!
//! The controller owns state; these operations run in its ordered fixed phases.

use super::*;
use crate::input::FieldInputStatus;

use std::f32::consts::TAU;

/// Drives active scripted movement controllers during fixed simulation.
///
/// This system moves the [`FieldBody`] and updates its facing. It does not emit
/// completion, remove controllers, or change animation state. Fixed state
/// update re-checks completion and owns final snap plus VM-visible completion.
/// Walkmesh ownership follows accepted position updates so runtime position
/// and movement floor stay synchronized in the fixed field frame.
pub(in crate::movement) fn field_movement_drive_scripted_controllers(
    time: Res<Time>,
    input_status: Res<FieldInputStatus>,
    slip_state: Res<FieldMovementSlipState>,
    vm_direction_authority: Res<FieldVmDirectionAuthorityFrame>,
    mut model_queries: ParamSet<(
        Query<
            (
                Entity,
                &mut FieldBody,
                &FieldMovementController,
                &FieldEntity,
            ),
            With<FieldModel>,
        >,
        Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
    )>,
    walkmeshes: Res<FieldWalkmesh>,
    field_vm: Res<FieldVmResource>,
    mut diagnostics: ResMut<FieldMovementDiagnosticsDisplay>,
) {
    let delta_seconds = time.delta_secs();
    let target_snapshot: Vec<(EntityIndex, Vec2)> = model_queries
        .p1()
        .iter()
        .map(|(_, fe, body)| {
            (
                fe.entity_index.clone(),
                Vec2::new(body.position.x, body.position.y),
            )
        })
        .collect();
    let entity_collision_sources: Vec<EntityCollisionSource> = model_queries
        .p1()
        .iter()
        .map(|(entity, field_entity, body)| EntityCollisionSource {
            entity,
            entity_index: field_entity.entity_index.clone(),
            position: body.position,
            radius: field_entity.collision_radius,
            solid: field_entity.solid,
        })
        .collect();
    let mut diagnostics_cleared = false;

    for (entity, mut body, controller, field_entity) in model_queries.p0().iter_mut() {
        if controller.paused {
            continue;
        }

        let current_planar = Vec2::new(body.position.x, body.position.y);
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
                    continue;
                };
                (*target_pos, *stop_distance)
            }
        };

        let planar_distance = current_planar.distance(target_position);
        match &controller.target {
            FieldMovementTarget::Position(_) => {
                if coordinate_target_reached(
                    current_planar,
                    target_position,
                    movement_controller_speed(&controller.speed, field_entity),
                ) {
                    continue;
                }
            }
            FieldMovementTarget::Entity { .. } => {
                if planar_distance <= stop_distance {
                    continue;
                }
            }
        }

        // The direction comes from whole field units and has 256 steps per turn. An exact
        // direction leaves field `southmk2`, entity 3, script 5 oscillating outside its
        // arrival range next to a wall.
        let target_delta = target_position.floor() - current_planar.floor();
        if target_delta == Vec2::ZERO {
            continue;
        }
        let raw_angle = (target_delta.y.atan2(target_delta.x) * 256.0 / TAU).round();
        let (sin_angle, cos_angle) = (raw_angle * TAU / 256.0).sin_cos();
        let direction = Vec3::new(cos_angle, sin_angle, 0.0);

        let speed = capped_movement_speed(
            movement_controller_speed(&controller.speed, field_entity),
            planar_distance,
            delta_seconds,
        );
        let movement = FieldMovement {
            direction,
            speed,
            running: speed > field_entity.run_speed_threshold,
            input_facing: None,
        };
        let requested_distance = movement.speed * delta_seconds;
        let movement_context =
            MovementSolverContext::from_runtime_state(field_entity, true, &input_status);
        let target_limit = match &controller.target {
            FieldMovementTarget::Position(_) => MovementTargetLimit::Coordinate { target_position },
            FieldMovementTarget::Entity { .. } => MovementTargetLimit::Unrestricted,
        };
        if !diagnostics_cleared {
            diagnostics.clear_probe_attempt();
            diagnostics_cleared = true;
        }
        let ignores_collision = quirks::movement::ignores_model_movement_collision(
            field_vm.field_name(),
            field_entity.field_model_id,
            field_entity.player_controlled,
        );
        let attempt_result = if ignores_collision {
            resolve_movement_without_collision(
                &movement,
                &body,
                requested_distance,
                walkmeshes.as_ref(),
                &target_limit,
            )
        } else {
            resolve_movement_attempt(
                &movement,
                entity,
                field_entity,
                &body,
                requested_distance,
                &entity_collision_sources,
                walkmeshes.as_ref(),
                movement_context,
                slip_state.active,
                &target_limit,
            )
        };
        diagnostics.extend_probes(attempt_result.debug_probes.clone());

        let rotation_update = match attempt_result.resolution {
            MovementResolution::Moved(resolved_movement) => {
                let rotation = resolved_movement.rotation();
                body.position = resolved_movement.position;
                body.walkmesh = Some(resolved_movement.walkmesh_id);
                Some(rotation)
            }
            MovementResolution::Blocked {
                facing_direction,
                walkmesh_id,
                ..
            } => {
                if let Some(walkmesh_id) = walkmesh_id {
                    body.walkmesh = Some(walkmesh_id);
                }
                facing_direction
                    .map(|direction| Quat::from_rotation_z(direction.y.atan2(direction.x)))
            }
        };

        if field_entity.script_facing_locked || field_entity.controller_facing_locked {
            continue;
        }
        if vm_direction_authority
            .entity_indices
            .contains(&field_entity.entity_index)
        {
            continue;
        }
        let Some(rotation_update) = rotation_update else {
            continue;
        };
        body.facing = rotation_update;
        body.input_facing = None;
    }
}

/// Requests fixed-frame locomotion animation for active scripted movement.
pub(in crate::movement) fn field_movement_apply_scripted_locomotion_animation(
    mut animation_requests: MessageWriter<FieldMovementAnimationPlayMessage>,
    scripted_models: Query<(&FieldEntity, &FieldMovementController), With<FieldModel>>,
) {
    for (field_entity, controller) in scripted_models.iter() {
        if controller.paused || controller.animation_suppressed {
            continue;
        }

        let movement_speed = movement_controller_speed(&controller.speed, field_entity);
        let animation = if movement_speed <= field_entity.run_speed_threshold {
            FieldAnimation::Walk
        } else {
            FieldAnimation::Run
        };
        animation_requests.write(FieldMovementAnimationPlayMessage {
            entity_index: field_entity.entity_index.clone(),
            animation,
            speed: FIELD_MOVEMENT_ANIMATION_SPEED,
            replay_policy: FieldAnimationReplayPolicy::KeepIfAlreadyPlaying,
        });
    }
}

/// Resolves the movement speed for one active controller.
pub(super) fn movement_controller_speed(speed: &MovementSpeed, field_entity: &FieldEntity) -> f32 {
    match speed {
        MovementSpeed::Entity => field_entity.movement_speed,
        MovementSpeed::Override { speed } => *speed,
    }
}

/// Caps one requested movement speed so one frame cannot overshoot a coordinate target.
pub(super) fn capped_movement_speed(
    max_speed: f32,
    planar_distance: f32,
    delta_seconds: f32,
) -> f32 {
    if delta_seconds <= f32::EPSILON {
        return max_speed;
    }

    max_speed.min(planar_distance / delta_seconds)
}
