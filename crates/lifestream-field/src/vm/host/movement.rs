//! Applies the movement commands of field scripts.
//!
//! Placements and direction commands change the body of the entity at once,
//! so later opcodes of the same tick read them. A script entity without a
//! body keeps its pose in [`FieldSimulation`] until a model is bound to it.
//! Controllable-entity and movement-control changes become their messages,
//! which other systems also write. The other commands go to their consumers
//! as [`FieldScript`].

use crate::{
    body::FieldBody,
    map::walkmesh::FieldWalkmesh,
    movement::{
        position::{body_position, place_body},
        rotation::{face_body, FieldRotationQuatExt, FieldVmDirectionAuthorityFrame},
        FieldMovementControlMessage, FieldMovementSetControllableMessage,
    },
    simulation::FieldSimulation,
    vm::FieldScript,
};

use bevy::{
    ecs::{message::MessageWriter, system::SystemParam},
    prelude::*,
};
use lifestream_vm_field::{EntityIndex, EntityPosition, FieldRotation, MovementCommand};

/// Groups the bodies and the message writers of the movement subsystems.
#[derive(SystemParam)]
pub(super) struct FieldMovementCommandTargets<'w, 's> {
    /// Bodies of the field models.
    bodies: Query<'w, 's, &'static mut FieldBody>,
    /// Walkmesh that placements resolve their triangle against.
    walkmeshes: Res<'w, FieldWalkmesh>,
    /// Entities that direction commands turned in the current tick.
    direction_authority: ResMut<'w, FieldVmDirectionAuthorityFrame>,
    /// Commands that cancel running turns.
    commands: Commands<'w, 's>,
    /// Writer for controllable-entity updates.
    controllable_messages: MessageWriter<'w, FieldMovementSetControllableMessage>,
    /// Writer for player movement-control updates.
    control_messages: MessageWriter<'w, FieldMovementControlMessage>,
}

/// Returns the position of a script entity from its body or its stored placement.
pub(super) fn position(
    entity: &EntityIndex,
    targets: &FieldMovementCommandTargets,
    simulation: &FieldSimulation,
) -> Option<EntityPosition> {
    match simulation
        .entity(entity)
        .and_then(|bound| targets.bodies.get(bound).ok())
    {
        Some(body) => Some(body_position(body)),
        None => simulation.unbound_poses.position(entity),
    }
}

/// Returns the facing of a script entity from its body or its stored pose.
///
/// A body that player input walks reports its input facing
/// ([`FieldBody::input_facing`]), so script checks for an exact facing pass
/// as in the original.
pub(super) fn direction(
    entity: &EntityIndex,
    targets: &FieldMovementCommandTargets,
    simulation: &FieldSimulation,
) -> FieldRotation {
    match simulation
        .entity(entity)
        .and_then(|bound| targets.bodies.get(bound).ok())
    {
        Some(body) => body
            .input_facing
            .unwrap_or_else(|| FieldRotation::from_quat(&body.facing)),
        None => simulation.unbound_poses.direction(entity),
    }
}

/// Forgets the direction commands of the previous tick.
///
/// Runs before each field VM tick.
pub(super) fn begin_tick(targets: &mut FieldMovementCommandTargets) {
    targets.direction_authority.entity_indices.clear();
}

/// Applies a movement command of a field script.
pub(super) fn apply(
    command: MovementCommand,
    writers: &mut FieldMovementCommandTargets,
    simulation: &mut FieldSimulation,
    scripts: &mut MessageWriter<FieldScript<MovementCommand>>,
) {
    match command {
        MovementCommand::SetEntityPosition {
            entity,
            x,
            y,
            z,
            walkmesh,
        } => {
            let body = simulation
                .entity(&entity)
                .and_then(|bound| writers.bodies.get_mut(bound).ok());
            match body {
                Some(mut body) => {
                    place_body(&mut body, x, y, z, walkmesh, &writers.walkmeshes);
                }
                None => {
                    simulation.unbound_poses.place(entity, x, y, z, walkmesh);
                }
            }
        }
        MovementCommand::SetEntityDirection { entity, direction } => {
            let bound = simulation.entity(&entity);
            match bound
                .and_then(|bound| writers.bodies.get_mut(bound).ok().map(|body| (bound, body)))
            {
                Some((bound, mut body)) => face_body(
                    bound,
                    &entity,
                    &mut body,
                    &direction,
                    &mut writers.commands,
                    &mut writers.direction_authority,
                    simulation,
                ),
                None => {
                    writers
                        .direction_authority
                        .entity_indices
                        .push(entity.clone());
                    simulation.unbound_poses.face(entity, direction);
                }
            }
        }
        MovementCommand::SetControllableEntity { entity } => {
            writers
                .controllable_messages
                .write(FieldMovementSetControllableMessage {
                    entity_index: entity,
                });
        }
        MovementCommand::MovementControl { enabled } => {
            writers
                .control_messages
                .write(FieldMovementControlMessage { enabled });
        }
        command => {
            scripts.write(FieldScript(command));
        }
    }
}
