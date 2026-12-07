//! Player-character binding for field entities.
//!
//! This module applies VM player-binding commands after model assignment. It
//! tags field entities with their [`CharacterId`] and provides a player
//! control fallback when no routed [`FieldMovementSetControllableMessage`]
//! exists for the command batch.

use super::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    camera::position::{FieldCameraSetWindowMode, FieldCameraWindowMode},
    movement::FieldMovementSetControllableMessage,
};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_vm_field::{CharacterId, EntityCommand};
use log::{trace, warn};

/// Component that marks a field entity as a player character.
#[derive(Component, Debug, Clone)]
pub struct PlayerCharacter {
    /// [`CharacterId`] owned by this field entity.
    pub character: CharacterId,
}

/// Applies player-character binding messages after script command routing.
pub(super) fn field_entity_apply_player_messages(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut player_messages: MessageReader<FieldScript<EntityCommand>>,
    field_entities: Query<(Entity, &FieldEntity)>,
    mut camera_window_event: MessageWriter<FieldCameraSetWindowMode>,
    mut controllable_events: ParamSet<(
        MessageReader<FieldMovementSetControllableMessage>,
        MessageWriter<FieldMovementSetControllableMessage>,
    )>,
) {
    // A queued controllable-entity message is authoritative for this batch.
    // The leader fallback only fills the gap when no control message was routed.
    let routed_control = controllable_events.p0().read().next().is_some();

    for (entity_index, character, is_party_leader) in
        player_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                EntityCommand::SetEntityPC {
                    entity,
                    character,
                    is_party_leader,
                } => Some((entity, character, *is_party_leader)),
                _ => None,
            })
    {
        let result = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get(entity).ok());

        let Some((entity, _)) = result else {
            warn!(
                "Failed to assign FF7 player character {:?} because no field entity matches entity index {}",
                character, entity_index
            );
            continue;
        };

        if is_party_leader && !routed_control {
            controllable_events
                .p1()
                .write(FieldMovementSetControllableMessage {
                    entity_index: entity_index.clone(),
                });
            camera_window_event.write(FieldCameraSetWindowMode(
                FieldCameraWindowMode::FollowsPlayableCharacter,
            ));
            trace!(
                "Set FF7 entity {} as party leader fallback (controllable + camera)",
                entity_index
            );
        }

        commands.entity(entity).insert(PlayerCharacter {
            character: *character,
        });
    }
}
