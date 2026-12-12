//! Ladder movement controller.
//!
//! Scripted ladder movement moves an entity along a straight line from its
//! current position to a target position. Player-controlled entities require
//! semantic direction input to advance or reverse along the path. Non-player
//! entities move automatically at a fixed rate.
//!
//! The integer 3D distance is divided by `4` to produce a fixed-frame step
//! count. Progress is stored as the current step number and the entity
//! position is derived by linear interpolation between start and target.
//!
//! On forward completion the destination walkmesh triangle is assigned.
//! On backward cancellation (player only) the entity snaps back to start
//! and the walkmesh is left unchanged.
//!
//! The request tick only sets the climb up. A climb of `n` steps reaches its
//! end `n` ticks later and reports completion in the following tick, so the
//! script resumes two ticks after the last step. The landed entity keeps its
//! climb pose until that tick: [`FieldLadderLanding`] holds back the player's
//! stand pose in the landing tick, so a script can set the next pose first.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    animation::{
        FieldAnimation, FieldAnimationReplayPolicy, FieldAnimationSetSpeedMessage,
        FieldMovementAnimationPlayMessage,
    },
    body::FieldBody,
    entity::FieldEntity,
    input::FieldInputStatus,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
    model::FieldModel,
    movement::rotation::{face_body, FieldVmDirectionAuthorityFrame},
};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_vm_field::{
    EntityCompletionKind, EntityIndex, EntityOperationKind, FieldRotation, MovementCommand,
    OperationCommand,
};
use log::warn;

use super::{model::FieldMovement, FieldMovementAnimationHandoff};

/// The movement direction of a ladder climb on the previous frame.
/// Used to avoid re-sending animation messages when the direction
/// has not changed, which would restart the clip from the beginning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LadderAnimDirection {
    /// Moving toward the target.
    Forward,
    /// Moving toward the start.
    Backward,
    /// Not moving (player is idle on the ladder).
    Idle,
}

/// Runtime state for one active ladder climb.
///
/// Attached as a component to the climbing entity. While present, normal
/// player movement input and line trigger detection are suppressed.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldLadderController {
    /// Field VM entity index for completion reporting.
    entity_index: EntityIndex,
    /// Position snapshot when the climb started.
    start: Vec3,
    /// Destination position.
    target: Vec3,
    /// Which d-pad key advances toward the target.
    forward_key: LadderKey,
    /// Which d-pad key reverses toward the start.
    backward_key: LadderKey,
    /// Animation id from field script data.
    animation: u8,
    /// Entity facing direction during the climb.
    direction: FieldRotation,
    /// Animation speed factor passed to the animation system.
    speed: f32,
    /// Current fixed-frame step along the path (`0` = start, `total_frames` = target).
    current_frame: u32,
    /// Total fixed-frame steps required to reach the target.
    total_frames: u32,
    /// Destination walkmesh triangle ID, assigned on forward completion.
    destination_walkmesh: WalkmeshID,
    /// Whether the setup tick has passed. The animation update applies the
    /// initial animation and facing while it is unset; the drive sets it
    /// later in the same tick.
    started: bool,
    /// Last animation direction sent to the animation system. A new
    /// animation message is only emitted when this changes to avoid
    /// restarting the clip every frame.
    anim_direction: LadderAnimDirection,
}

/// Marks an entity whose ladder climb ended in the current fixed frame.
///
/// [`field_movement_drive_ladder`] inserts it at the landing and removes it in
/// the next frame, after the script that waits for the climb has resumed. The
/// player's stand pose is not requested while it is present, so chained ladders
/// in field `blin63_t` and the exit of field `blin66_4` keep the climb pose.
#[derive(Component, Debug)]
pub(crate) struct FieldLadderLanding;

/// Receives ladder messages and attaches ladder controllers to field entities.
///
/// Starting a ladder clears any stale locomotion-owned movement and
/// delayed idle state on the addressed entity so the ladder controller
/// becomes authoritative on the next fixed field frame.
pub(super) fn field_movement_apply_ladder(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut ladder_messages: MessageReader<FieldScript<MovementCommand>>,
    field_models: Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
    walkmesh: Res<FieldWalkmesh>,
) {
    for (
        entity_index,
        target_x,
        target_y,
        target_z,
        target_walkmesh,
        forward_key,
        backward_key,
        animation,
        direction,
        speed,
    ) in ladder_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MovementCommand::ClimbLadder {
                entity,
                x,
                y,
                z,
                walkmesh,
                forward_key,
                backward_key,
                animation,
                direction,
                speed,
            } => Some((
                entity,
                f32::from(*x),
                f32::from(*y),
                f32::from(*z),
                *walkmesh,
                forward_key,
                backward_key,
                *animation,
                direction,
                *speed,
            )),
            _ => None,
        })
    {
        let field_model = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get(entity).ok());

        let Some((entity, _, body)) = field_model else {
            warn!(
                "Failed to start ladder climb for entity {} because no field entity matches",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Ladder);
            continue;
        };

        let dest_walkmesh_id = WalkmeshID::from_raw_u16(target_walkmesh);
        if walkmesh.triangle(&dest_walkmesh_id).is_none() {
            warn!(
                "Ladder climb for entity {} targets walkmesh {} which does not exist",
                entity_index, target_walkmesh
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Ladder);
            continue;
        }

        let start = body.position;
        let target = Vec3::new(target_x, target_y, target_z);
        if !start.is_finite() || !target.is_finite() {
            warn!(
                "Ladder climb for entity {} has non-finite field coordinates",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Ladder);
            continue;
        }

        let start_x = start.x as i64;
        let start_y = start.y as i64;
        let start_z = start.z as i64;
        let target_x = target.x as i64;
        let target_y = target.y as i64;
        let target_z = target.z as i64;
        let dx = target_x - start_x;
        let dy = target_y - start_y;
        let dz = target_z - start_z;
        let Some(distance_squared) = dx
            .checked_mul(dx)
            .and_then(|x2| dy.checked_mul(dy).and_then(|y2| x2.checked_add(y2)))
            .and_then(|xy2| dz.checked_mul(dz).and_then(|z2| xy2.checked_add(z2)))
        else {
            warn!(
                "Ladder climb for entity {} has out-of-range field coordinates",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Ladder);
            continue;
        };
        // Ladder movement uses integer field-coordinate distance:
        // total_frames = isqrt(dx^2 + dy^2 + dz^2) / 4.
        let raw_total_frames = ((distance_squared as u64).isqrt() / 4).max(1);
        let Ok(total_frames) = u32::try_from(raw_total_frames) else {
            warn!(
                "Ladder climb for entity {} has too many fixed-frame steps",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Ladder);
            continue;
        };

        commands
            .entity(entity)
            .remove::<FieldMovement>()
            .remove::<FieldMovementAnimationHandoff>()
            .insert(FieldLadderController {
                entity_index: entity_index.clone(),
                start,
                target,
                forward_key: *forward_key,
                backward_key: *backward_key,
                animation,
                direction: *direction,
                speed,
                current_frame: 0,
                total_frames,
                destination_walkmesh: dest_walkmesh_id,
                started: false,
                anim_direction: LadderAnimDirection::Idle,
            });
    }
}

/// Cancels active ladder controllers due to VM priority preemption.
pub(super) fn field_movement_cancel_ladders(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut cancel_messages: MessageReader<FieldScript<OperationCommand>>,
    climbing_models: Query<(Entity, &FieldLadderController), With<FieldModel>>,
) {
    for entity_index in cancel_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            OperationCommand::CancelEntityOperation {
                entity,
                kind: EntityOperationKind::Ladder,
            } => Some(entity),
            _ => None,
        })
    {
        let Some((entity, _)) = simulation
            .entity(entity_index)
            .and_then(|entity| climbing_models.get(entity).ok())
        else {
            continue;
        };

        commands.entity(entity).remove::<FieldLadderController>();
    }
}

/// Updates fixed-frame ladder facing and animation state.
///
/// Player-controlled entities require semantic input matching the configured
/// forward/backward directions. Non-player entities play the forward climb loop.
/// Position movement and completion happen in [`field_movement_drive_ladder`].
pub(super) fn field_movement_update_ladder_animation(
    input: Res<FixedPlayerInput>,
    input_status: Res<FieldInputStatus>,
    mut animation_writer: MessageWriter<FieldMovementAnimationPlayMessage>,
    mut animation_speed_writer: MessageWriter<FieldAnimationSetSpeedMessage>,
    mut commands: Commands,
    mut direction_authority: ResMut<FieldVmDirectionAuthorityFrame>,
    mut simulation: ResMut<FieldSimulation>,
    mut climbing_models: Query<
        (
            Entity,
            &FieldEntity,
            &mut FieldBody,
            &mut FieldLadderController,
        ),
        With<FieldModel>,
    >,
) {
    for (entity, field_entity, mut body, mut controller) in climbing_models.iter_mut() {
        let is_manual = field_entity.player_controlled && input_status.player_movement_allowed();
        let (forward_held, backward_held) = if is_manual {
            (
                input.is_movement_held(ladder_key_to_input_button(&controller.forward_key)),
                input.is_movement_held(ladder_key_to_input_button(&controller.backward_key)),
            )
        } else {
            (false, false)
        };

        // One-time initialization: set facing direction and start animation.
        if !controller.started {
            face_body(
                entity,
                &controller.entity_index,
                &mut body,
                &controller.direction,
                &mut commands,
                &mut direction_authority,
                &mut simulation,
            );

            // Seed the initial ladder animation from the held semantic
            // direction so entering the ladder with input already held does
            // not leave the model paused until the next frame.
            let initial_direction = if is_manual {
                if forward_held && !backward_held {
                    LadderAnimDirection::Forward
                } else if backward_held && !forward_held {
                    LadderAnimDirection::Backward
                } else {
                    LadderAnimDirection::Idle
                }
            } else {
                LadderAnimDirection::Forward
            };
            let initial_speed = match &initial_direction {
                LadderAnimDirection::Forward => controller.speed,
                LadderAnimDirection::Backward => -controller.speed,
                LadderAnimDirection::Idle => 0.0,
            };

            animation_writer.write(FieldMovementAnimationPlayMessage {
                entity_index: controller.entity_index.clone(),
                animation: FieldAnimation::Raw(controller.animation),
                speed: initial_speed,
                replay_policy: FieldAnimationReplayPolicy::Restart,
            });
            controller.anim_direction = initial_direction;
        }

        if is_manual {
            let new_direction = if forward_held && !backward_held {
                LadderAnimDirection::Forward
            } else if backward_held && !forward_held {
                LadderAnimDirection::Backward
            } else {
                LadderAnimDirection::Idle
            };

            // Only send a new animation message when the direction changes.
            // Sending every frame would restart the clip from the beginning.
            if new_direction != controller.anim_direction {
                let anim_speed = match &new_direction {
                    LadderAnimDirection::Forward => controller.speed,
                    LadderAnimDirection::Backward => -controller.speed,
                    LadderAnimDirection::Idle => 0.0,
                };

                // When transitioning to/from idle we need to change playback
                // speed. Use a speed message to avoid restarting the clip.
                animation_speed_writer.write(FieldAnimationSetSpeedMessage {
                    entity_index: controller.entity_index.clone(),
                    speed: anim_speed,
                });

                controller.anim_direction = new_direction;
            }
        }
    }
}

/// Steps active ladder controllers by a frame during fixed field simulation.
///
/// The request tick only sets the climb up. Later ticks first check the end
/// in the climb direction: a climb at its end lands the entity and reports
/// completion, which the VM pulls at the next tick. Otherwise the climb moves
/// a frame toward that end. A landing inserts [`FieldLadderLanding`], and the
/// next run removes it.
pub(super) fn field_movement_drive_ladder(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut climbing_models: Query<
        (Entity, &mut FieldBody, &mut FieldLadderController),
        With<FieldModel>,
    >,
    landings: Query<Entity, With<FieldLadderLanding>>,
) {
    for entity in &landings {
        commands.entity(entity).remove::<FieldLadderLanding>();
    }

    for (entity, mut body, mut controller) in climbing_models.iter_mut() {
        if !controller.started {
            controller.started = true;
            continue;
        }

        match controller.anim_direction {
            LadderAnimDirection::Forward if controller.current_frame >= controller.total_frames => {
                body.position = controller.target;
                body.walkmesh = Some(controller.destination_walkmesh);
            }
            LadderAnimDirection::Backward if controller.current_frame == 0 => {
                body.position = controller.start;
            }
            LadderAnimDirection::Forward | LadderAnimDirection::Backward => {
                if controller.anim_direction == LadderAnimDirection::Forward {
                    controller.current_frame += 1;
                } else {
                    controller.current_frame -= 1;
                }
                let progress = controller.current_frame as f32 / controller.total_frames as f32;
                body.position = controller.start.lerp(controller.target, progress);
                continue;
            }
            LadderAnimDirection::Idle => continue,
        }

        simulation.complete(
            controller.entity_index.clone(),
            EntityCompletionKind::Ladder,
        );
        commands
            .entity(entity)
            .remove::<FieldLadderController>()
            .insert(FieldLadderLanding);
    }
}

/// Maps a [`LadderKey`] to the corresponding semantic direction button.
fn ladder_key_to_input_button(key: &LadderKey) -> InputButton {
    match key {
        LadderKey::Up => InputButton::Up,
        LadderKey::Down => InputButton::Down,
        LadderKey::Left => InputButton::Left,
        LadderKey::Right => InputButton::Right,
    }
}

// Re-export the VM-side LadderKey so callers do not need a direct
// dependency on the `lifestream-vm-field` crate for the enum.
pub(crate) use lifestream_vm_field::LadderKey;
