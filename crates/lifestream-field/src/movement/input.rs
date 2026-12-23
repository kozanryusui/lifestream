//! Player-input handling and VM-driven movement gating for field models.
//!
//! Direction buttons move the player along the field's control direction. A held
//! page button turns that direction by 45 degrees: page next clockwise, page
//! previous counterclockwise. The stick ignores the page buttons.
//! Left stick tilt moves the player relative to the camera's horizontal axes,
//! at a speed scaled by the tilt.
//!
//! Both also give the facing byte that scripts read
//! ([`FieldMovement::input_facing`]): one of the eight directions of the
//! buttons, as the original's input only gives these. The stick snaps to the
//! nearest one; its walk keeps the exact stick direction.

use crate::{
    camera::FieldCamera, entity::FieldEntity, input::FieldInputStatus, model::FieldModel,
    simulation::FieldSimulation,
};
use lifestream_app::player_input::{AnalogStick, FixedPlayerInput, InputButton};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::FieldRotation;
use std::f32::consts::FRAC_PI_4;

use super::{
    controller::FieldMovementController, jump::FieldJumpController, ladder::FieldLadderController,
    model::FieldMovement, rotation::FieldRotationQuatExt,
};

/// Message that enables or disables player movement input.
///
/// Originates from field VM movement-control commands. When disabled,
/// directional input is ignored but UI input (dialog confirm, menu) still
/// works.
#[derive(Message, Debug)]
pub(crate) struct FieldMovementControlMessage {
    /// Whether the player may move.
    pub enabled: bool,
}

/// Stores the field camera control rotation used by player movement input.
///
/// Initialized from loaded field data during [`crate::FieldPhase::Load`].
/// The value stays authoritative for player input until the next field load.
#[derive(Resource, Debug)]
pub(crate) struct FieldMovementControlDirection {
    /// Camera-relative movement rotation in Bevy world space.
    pub rotation: Quat,
}

/// Applies [`FieldMovementControlMessage`] to the movement lock of [`FieldInputStatus`].
pub(super) fn field_movement_apply_control(
    mut messages: MessageReader<FieldMovementControlMessage>,
    mut input_status: ResMut<FieldInputStatus>,
) {
    for message in messages.read() {
        input_status.set_movement_control_enabled(message.enabled);
    }
}

/// Stops player-owned movement immediately when the VM disables control.
///
/// This runs during `FixedUpdate` [`crate::FieldVmSystems::VmApply`]
/// so the [`super::model::FieldMovement`] component is removed before fixed movement
/// simulation. That prevents one stale movement frame from overwriting a
/// script direction of the same frame.
pub(super) fn field_movement_stop_player_on_control_disable(
    mut commands: Commands,
    mut control_messages: MessageReader<FieldMovementControlMessage>,
    field_models: Query<(Entity, &FieldEntity, Has<FieldMovement>), With<FieldModel>>,
) {
    let mut control_disabled = false;
    for message in control_messages.read() {
        if !message.enabled {
            control_disabled = true;
        }
    }

    if !control_disabled {
        return;
    }

    let Some((entity, _field_entity, was_moving)) = field_models
        .iter()
        .find(|(_, field_entity, _)| field_entity.player_controlled)
    else {
        return;
    };

    if was_moving {
        commands.entity(entity).remove::<FieldMovement>();
    }
}

/// Applies semantic player input to the player-controlled field model.
///
/// The player-controlled entity is identified by the `player_controlled`
/// flag on [`FieldEntity`], which is set by the `SetControllableEntity`
/// script command. This ensures exactly one entity receives input at a time.
///
/// Entities with an active [`FieldMovementController`] (scripted walk),
/// [`FieldJumpController`] (parabolic jump), or [`FieldLadderController`]
/// (ladder climb) are excluded. The original game dispatches by movement
/// type: type 0 handles player input while types 1/3/4/5 handle scripted
/// movement. This filter achieves the same effect.
///
/// The player walks, and runs at [`FieldEntity::default_run_speed`] while
/// [`InputButton::Cancel`] is held. While a background movie plays
/// ([`FieldSimulation::background_movie`]) both speeds are 1.5 times as fast.
/// Normal walking sets the speed every frame, so MSped values of
/// [`FieldEntity::movement_speed`] only persist during scripted movement.
/// The button also selects the walk or run animation. Scripts such as field
/// `junonr4`, entity 5, which remap the walk animation, depend on this.
///
/// Left stick tilt has priority over the direction buttons. It ignores
/// [`FieldMovementControlDirection`] and [`InputButton::Cancel`]: the run
/// speed scales by [`AnalogStick::magnitude`], and speeds above
/// [`FieldEntity::run_speed_threshold`] select the run animation.
pub(super) fn field_movement_input(
    mut commands: Commands,
    input: Res<FixedPlayerInput>,
    field_models: Query<
        (Entity, &FieldEntity),
        (
            With<FieldModel>,
            Without<FieldMovementController>,
            Without<FieldJumpController>,
            Without<FieldLadderController>,
        ),
    >,
    input_status: Res<FieldInputStatus>,
    control_direction: Res<FieldMovementControlDirection>,
    field_camera: Option<Res<FieldCamera>>,
    simulation: Res<FieldSimulation>,
) {
    let Some((entity, field_entity)) = field_models.iter().find(|(_, fe)| fe.player_controlled)
    else {
        return;
    };

    // Input capture and movement-control gating both make player movement consume no held keys.
    if !input_status.player_movement_allowed() {
        commands.entity(entity).remove::<FieldMovement>();
        return;
    }

    // Walk raw speed = raw_scale * 2 and run raw speed = raw_scale * 8, so
    // the walk speed is a quarter of the run speed. A background movie raises
    // them to raw_scale * 3 and raw_scale * 12.
    let running = input.is_held(InputButton::Cancel);
    let movie = if simulation.background_movie {
        1.5
    } else {
        1.0
    };
    let speed = if running {
        field_entity.default_run_speed * movie
    } else {
        field_entity.default_run_speed / 4.0 * movie
    };

    let stick = input.movement_stick();
    let stick_direction = stick.as_ref().and_then(|stick| {
        let camera = field_camera.as_ref()?;
        Some((stick_ground_direction(camera, stick)?, stick))
    });
    if let Some((direction, stick)) = stick_direction {
        // The stick deflection alone sets the speed, from standing to running;
        // Cancel only switches digital movement between walking and running.
        let speed = field_entity.default_run_speed * movie * stick.magnitude;
        // Scripts that test an exact facing expect one of the button
        // directions, so the stick reports the nearest one. In control
        // space the button directions lie at multiples of 45 degrees.
        let local = control_direction.rotation.inverse().mul_vec3(direction);
        let angle = (local.y.atan2(local.x) / FRAC_PI_4).round() * FRAC_PI_4;
        let snapped = control_direction
            .rotation
            .mul_vec3(Vec3::new(angle.cos(), angle.sin(), 0.0));
        commands.entity(entity).insert(FieldMovement {
            direction,
            speed,
            running: speed > field_entity.run_speed_threshold,
            input_facing: Some(facing_of(snapped)),
        });
        return;
    }

    let (mut target_x, mut target_y): (f32, f32) = (0.0, 0.0);
    if input.is_movement_held(InputButton::Up) {
        target_x += 1.0;
    }
    if input.is_movement_held(InputButton::Down) {
        target_x -= 1.0;
    }
    if input.is_movement_held(InputButton::Left) {
        target_y += 1.0;
    }
    if input.is_movement_held(InputButton::Right) {
        target_y -= 1.0;
    }

    let has_direction = target_x.abs() >= 0.1 || target_y.abs() >= 0.1;

    if !has_direction {
        commands.entity(entity).remove::<FieldMovement>();
        return;
    }

    // Control space has Up on X and Left on Y, so a positive turn is
    // counterclockwise on screen. Page next wins when both are held.
    let turn = if input.is_movement_held(InputButton::PageNext) {
        -FRAC_PI_4
    } else if input.is_movement_held(InputButton::PagePrevious) {
        FRAC_PI_4
    } else {
        0.0
    };
    let direction = control_direction
        .rotation
        .mul_vec3(Quat::from_rotation_z(turn) * Vec3::new(target_x, target_y, 0.0).normalize());
    commands.entity(entity).insert(FieldMovement {
        direction,
        speed,
        running,
        input_facing: Some(facing_of(direction)),
    });
}

/// Returns the facing byte of a walk direction in the walkmesh XY plane, as
/// the walk solver turns the body toward it.
fn facing_of(direction: Vec3) -> FieldRotation {
    FieldRotation::from_quat(&Quat::from_rotation_z(direction.y.atan2(direction.x)))
}

/// Returns the unit ground direction for a stick direction, in the walkmesh XY plane.
///
/// Stick right follows the camera's right axis flattened onto the ground. Stick
/// up follows the perpendicular ground direction that leads away from the camera.
/// Field cameras sit low, so the projected image of the ground can compress
/// or flip with the walkmesh height, and the camera axes stay independent of both.
/// Returns `None` when the camera's right axis has no horizontal part.
fn stick_ground_direction(camera: &FieldCamera, stick: &AnalogStick) -> Option<Vec3> {
    let right = camera
        .current_position
        .transform
        .right()
        .truncate()
        .try_normalize()?;
    // Field X, Y and Z form a right-handed basis with Z up, so a quarter turn
    // counterclockwise from the right axis leads away from the camera.
    let ground = right * stick.direction.x + right.perp() * stick.direction.y;
    ground.extend(0.0).try_normalize()
}
