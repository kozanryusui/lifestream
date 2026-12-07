//! Walkmesh collision lock state lives here.

use crate::map::walkmesh::FieldWalkmesh;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::MovementCommand;

/// Applies walkmesh triangle lock state from `IdLck`.
pub fn field_movement_apply_walkmesh_lock(
    mut messages: MessageReader<FieldScript<MovementCommand>>,
    mut walkmeshes: ResMut<FieldWalkmesh>,
) {
    for (walkmesh_id, enabled) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MovementCommand::SetWalkmeshCollisionState { walkmesh, enabled } => {
                Some((*walkmesh, *enabled))
            }
            _ => None,
        })
    {
        walkmeshes.set_triangle_collision_enabled(walkmesh_id, enabled);
    }
}
