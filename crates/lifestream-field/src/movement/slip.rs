//! Player walkmesh-slide retry limit state.
//!
//! Slip state belongs to script line triggers. The line-trigger
//! evaluator writes whether the player is near a slip-enabled line after
//! movement, and the next movement frame reads that latched state to reduce
//! player movement from sixteen probe sets to two probe sets.

use crate::triggers::line_entity::FieldLineEntity;
use crate::vm::FieldScript;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::MovementCommand;
use log::warn;

/// Resource that stores whether player walkmesh sliding is slip-limited.
///
/// Produced by line-trigger evaluation after movement and consumed by the next
/// movement solver frame. The value is field-local and resets on field load.
#[derive(Resource, Debug, Default)]
pub(crate) struct FieldMovementSlipState {
    /// Whether the player is near a slip-enabled line trigger.
    pub(crate) active: bool,
}

/// Applies slip state to entity-owned line triggers.
pub(super) fn field_movement_apply_slip_state(
    mut slip_messages: MessageReader<FieldScript<MovementCommand>>,
    mut line_entities: Query<&mut FieldLineEntity>,
) {
    for (entity_index, enabled) in
        slip_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetSlipState { entity, enabled } => Some((entity, *enabled)),
                _ => None,
            })
    {
        let Some(mut line_entity) = line_entities
            .iter_mut()
            .find(|line_entity| line_entity.entity_index == *entity_index)
        else {
            warn!(
                "Failed to apply SLIP for entity {} because no line trigger is assigned",
                entity_index
            );
            continue;
        };

        line_entity.slip_enabled = enabled;
    }
}
