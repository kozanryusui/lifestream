//! Parabolic jump movement controller.
//!
//! A script jump launches an entity in a parabolic arc from its current
//! position to a target XY on a specified walkmesh triangle. X and Y are
//! linearly interpolated over `duration_frames` frames. Z follows a
//! kinematic parabola: `z(t) = start_z + v0 * t - HALF_GRAVITY * t²`.
//!
//! The initial Z velocity is chosen so the entity lands exactly on the
//! destination walkmesh plane at frame N:
//! `v0 = (target_z - start_z) / N + N * HALF_GRAVITY`.
//!
//! No collision is applied during the jump. The fixed simulation steps the
//! jump in the original frame order: the request tick only sets the jump up,
//! ticks `1..=N` move the entity, and tick `N + 1` assigns the destination
//! walkmesh triangle and reports completion, so the script resumes in tick
//! `N + 2`. Render updates interpolate the position between ticks.

use crate::movement::FieldMovement;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    body::FieldBody,
    entity::FieldEntity,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
    model::FieldModel,
};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCompletionKind, EntityIndex, EntityOperationKind, MovementCommand, OperationCommand,
};
use log::warn;

/// Half-gravity constant in field units per frame squared.
///
/// The original game uses `16000` in Q19.12 fixed-point per frame squared.
/// In world units: `16000 / 4096 = 3.90625`. The kinematic formula uses
/// half-gravity in the `t²` term: `3.90625 / 2 = 1.953125`.
const HALF_GRAVITY: f32 = 1.953125;

/// Runtime state for one active parabolic jump.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldJumpController {
    /// The field VM entity index for completion reporting.
    entity_index: EntityIndex,
    /// Start position snapshot.
    start: Vec3,
    /// Target position (Z computed from walkmesh projection).
    target: Vec3,
    /// Initial Z velocity in field units per frame.
    z_velocity: f32,
    /// Total frame count for the arc.
    duration: u16,
    /// Frames already moved.
    step: u16,
    /// Whether the setup tick has passed.
    started: bool,
    /// Destination walkmesh triangle ID assigned on landing.
    destination_walkmesh: WalkmeshID,
}

/// Receives jump messages and attaches jump controllers to field entities.
///
/// Computes the target Z by projecting the target XY onto the destination
/// walkmesh triangle plane, then derives the initial Z velocity for the
/// parabolic arc.
pub(super) fn field_movement_apply_jump(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut jump_messages: MessageReader<FieldScript<MovementCommand>>,
    field_models: Query<(Entity, &FieldEntity, &FieldBody), With<FieldModel>>,
    walkmesh: Res<FieldWalkmesh>,
) {
    for (entity_index, target_x, target_y, target_walkmesh, duration_frames) in jump_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MovementCommand::JumpEntity {
                entity,
                x,
                y,
                walkmesh,
                duration_frames,
            } => Some((entity, *x, *y, *walkmesh, *duration_frames)),
            _ => None,
        })
    {
        let field_model = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get(entity).ok());

        let Some((entity, _, body)) = field_model else {
            warn!(
                "Failed to start jump for entity {} because no field entity matches",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Movement);
            continue;
        };

        let dest_walkmesh_id = WalkmeshID::from_raw_u16(target_walkmesh);
        let Some(dest_wt) = walkmesh.triangle(&dest_walkmesh_id) else {
            warn!(
                "Jump for entity {} targets walkmesh {} which does not exist",
                entity_index, target_walkmesh
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Movement);
            continue;
        };

        // Project target XY onto the destination walkmesh plane to find Z.
        let target_z = dest_wt
            .project_z_from_xy(target_x, target_y)
            .unwrap_or(body.position.z);

        let start = body.position;
        let target = Vec3::new(target_x, target_y, target_z);
        let n = f32::from(duration_frames);

        // Initial Z velocity: v0 = (target_z - start_z) / N + N * HALF_GRAVITY
        let z_velocity = if n > 0.0 {
            (target_z - start.z) / n + n * HALF_GRAVITY
        } else {
            0.0
        };

        // Player input does not move a jumping model, so a held direction of
        // the last input tick must not keep moving it.
        commands
            .entity(entity)
            .remove::<FieldMovement>()
            .insert(FieldJumpController {
                entity_index: entity_index.clone(),
                start,
                target,
                z_velocity,
                duration: duration_frames,
                step: 0,
                started: false,
                destination_walkmesh: dest_walkmesh_id,
            });
    }
}

/// Cancels active jump controllers due to VM priority preemption.
pub(super) fn field_movement_cancel_jumps(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut cancel_messages: MessageReader<FieldScript<OperationCommand>>,
    jumping_models: Query<(Entity, &FieldJumpController), With<FieldModel>>,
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
        let Some((entity, _)) = simulation
            .entity(entity_index)
            .and_then(|entity| jumping_models.get(entity).ok())
        else {
            continue;
        };

        commands.entity(entity).remove::<FieldJumpController>();
    }
}

/// Steps active jump controllers by a frame during fixed simulation.
///
/// The first tick after the request only sets the jump up. Later ticks move
/// X/Y linearly and Z on the parabola. The tick after the last movement lands
/// the entity, assigns the destination walkmesh triangle and reports
/// completion; the VM pulls it at the next tick.
pub(super) fn field_movement_step_jumps(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut jumping_models: Query<(Entity, &mut FieldBody, &mut FieldJumpController), With<FieldModel>>,
) {
    for (entity, mut body, mut controller) in jumping_models.iter_mut() {
        if !controller.started {
            controller.started = true;
            continue;
        }

        if controller.step >= controller.duration {
            body.position = controller.target;
            body.walkmesh = Some(controller.destination_walkmesh);
            simulation.complete(
                controller.entity_index.clone(),
                EntityCompletionKind::Movement,
            );
            commands.entity(entity).remove::<FieldJumpController>();
            continue;
        }

        controller.step += 1;
        let t = f32::from(controller.step);
        let progress = t / f32::from(controller.duration);
        let mut position = controller.start.lerp(controller.target, progress);
        // Kinematic Z: z(t) = start_z + v0 * t - HALF_GRAVITY * t²
        position.z = controller.start.z + controller.z_velocity * t - HALF_GRAVITY * t * t;
        body.position = position;
    }
}
