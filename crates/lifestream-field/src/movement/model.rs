//! Player/input movement intents, fixed solver outputs, and the VM facing writeback.

use crate::input::FieldInputStatus;
use crate::{
    animation::{FieldAnimation, FieldAnimationReplayPolicy, FieldMovementAnimationPlayMessage},
    body::FieldBody,
    encounter::FieldPlayerStep,
    entity::FieldEntity,
    map::walkmesh::FieldWalkmesh,
    model::FieldModel,
    quirks,
    simulation::FieldSimulation,
    vm::FieldVmResource,
};

use super::{
    controller::FieldMovementController,
    diagnostics::FieldMovementDiagnosticsDisplay,
    locomotion::FIELD_MOVEMENT_ANIMATION_SPEED,
    rotation::FieldVmDirectionAuthorityFrame,
    slip::FieldMovementSlipState,
    solver::{
        resolve_movement_attempt, resolve_movement_without_collision, EntityCollisionSource,
        MovementResolution, MovementSolverContext, MovementTargetLimit,
    },
};

use bevy::{ecs::message::MessageWriter, prelude::*};
use lifestream_vm_field::{FieldRotation, ModelEntityTrigger, TriggerRequest};

/// Active movement intent stored only on entities that currently want to move.
#[derive(Component, Debug, Clone)]
pub struct FieldMovement {
    /// The direction the field model wants to move in.
    pub direction: Vec3,
    /// The speed the field model wants to move at in pixels per second.
    pub speed: f32,
    /// Selects the run animation instead of the walk animation while the model moves.
    pub running: bool,
    /// Facing that player input asks for, one of the eight input directions;
    /// `None` for scripted movement. See [`FieldBody::input_facing`].
    pub input_facing: Option<FieldRotation>,
}

/// Moves all field models that currently have active movement intent.
///
/// Position and facing are written to the [`FieldBody`]. Facing rotation and
/// locomotion animation are resolved in this system after script commands
/// have applied.
/// This system owns player/input movement and commits the accepted walkmesh
/// state before scripted controllers resolve their fixed-frame movement.
/// Each accepted player step writes a [`FieldPlayerStep`] for the encounter roll.
/// Blocked movers keep the position they tried to reach in
/// [`FieldBody::attempted_position`] until this system runs again.
pub(super) fn field_movement_move_model(
    mut field_models: ParamSet<(
        Query<
            (Entity, &mut FieldMovement, &mut FieldBody, &FieldEntity),
            (With<FieldModel>, Without<FieldMovementController>),
        >,
        Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
        Query<&mut FieldBody, With<FieldModel>>,
    )>,
    walkmeshes: Res<FieldWalkmesh>,
    time: Res<Time>,
    input_status: Res<FieldInputStatus>,
    slip_state: Res<FieldMovementSlipState>,
    vm_direction_authority: Res<FieldVmDirectionAuthorityFrame>,
    mut animation_requests: MessageWriter<FieldMovementAnimationPlayMessage>,
    mut steps: MessageWriter<FieldPlayerStep>,
    mut diagnostics: ResMut<FieldMovementDiagnosticsDisplay>,
    field_vm: Res<FieldVmResource>,
    mut simulation: ResMut<FieldSimulation>,
) {
    // Triggers read the attempt of the latest movement only, so a stopped
    // player does not keep crossing lines with a stale target.
    for mut body in field_models.p2().iter_mut() {
        body.attempted_position = None;
    }
    let entity_collision_sources = collect_entity_collision_sources(&field_models.p1());
    let mut diagnostics_cleared = false;

    for (entity, mut movement, mut body, field_entity) in field_models.p0().iter_mut() {
        if !diagnostics_cleared {
            diagnostics.clear_player_attempt();
            diagnostics_cleared = true;
        }

        let requested_distance = movement.speed * time.delta_secs();
        let movement_context =
            MovementSolverContext::from_runtime_state(field_entity, false, &input_status);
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
                &MovementTargetLimit::Unrestricted,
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
                &MovementTargetLimit::Unrestricted,
            )
        };

        if let Some(blocked_border) = &attempt_result.blocked_border {
            diagnostics.push_blocked_border(blocked_border, true);
        }

        for entity_index in attempt_result.entity_contacts.iter() {
            simulation.trigger(TriggerRequest::Model {
                entity: entity_index.clone(),
                trigger: ModelEntityTrigger::Contact,
            });
        }
        diagnostics.extend_probes(attempt_result.debug_probes.clone());

        // Collect the facing to apply to the body after processing.
        let rotation_update;
        let requested_animation;

        match attempt_result.resolution {
            MovementResolution::Moved(resolved_movement) => {
                rotation_update = Some(resolved_movement.rotation());
                body.position = resolved_movement.position;
                body.walkmesh = Some(resolved_movement.walkmesh_id);
                movement.direction = resolved_movement.direction;

                if field_entity.player_controlled {
                    steps.write(FieldPlayerStep {
                        speed: movement.speed,
                    });
                }

                requested_animation = if movement.running {
                    FieldAnimation::Run
                } else {
                    FieldAnimation::Walk
                };
            }
            MovementResolution::Blocked {
                facing_direction,
                walkmesh_id,
                attempted_position,
            } => {
                body.attempted_position = attempted_position;
                rotation_update = facing_direction.map(|d| Quat::from_rotation_z(d.y.atan2(d.x)));
                if let Some(walkmesh_id) = walkmesh_id {
                    body.walkmesh = Some(walkmesh_id);
                }

                requested_animation = FieldAnimation::Idle;
            }
        }

        let facing_locked =
            field_entity.script_facing_locked || field_entity.controller_facing_locked;
        let has_vm_direction_authority = vm_direction_authority
            .entity_indices
            .contains(&field_entity.entity_index);
        if !facing_locked && !has_vm_direction_authority {
            if let Some(rotation_update) = rotation_update {
                body.facing = rotation_update;
                // Scripts read the input facing even while the solver bends the
                // walk. Slope projection bends the walked vector by a fraction of
                // a step, and a wall slide turns it to the wall's direction. The
                // original never slides a player who walks into a wall: the facing
                // byte stays at the held direction. Lines are crossed during such
                // slides, as at the jump lines of `las2_2`, so the slide must not
                // change the facing that scripts compare.
                body.input_facing = movement.input_facing;
            }
        }

        animation_requests.write(FieldMovementAnimationPlayMessage {
            entity_index: field_entity.entity_index.clone(),
            animation: requested_animation,
            speed: FIELD_MOVEMENT_ANIMATION_SPEED,
            replay_policy: FieldAnimationReplayPolicy::KeepIfAlreadyPlaying,
        });
    }
}

/// Snapshots the current entity-collision sources before movement mutates any bodies.
fn collect_entity_collision_sources(
    field_models: &Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
) -> Vec<EntityCollisionSource> {
    field_models
        .iter()
        .map(|(entity, field_entity, body)| EntityCollisionSource {
            entity,
            entity_index: field_entity.entity_index.clone(),
            position: body.position,
            radius: field_entity.collision_radius,
            solid: field_entity.solid,
        })
        .collect()
}
