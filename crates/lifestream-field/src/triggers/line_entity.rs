//! Entity-owned trigger-line state and detection.
//!
//! The VM can attach a trigger line to a field VM entity via `SetLineTrigger`.
//! This module stores the owning entity index, applies line geometry updates,
//! consumes the evaluated [`FieldTrigger`]
//! state, and emits VM line-trigger requests. Movement-driven requests obey
//! movement input permission, while stationary requests use field-specific
//! player-lock behavior.

use crate::vm::FieldScript;
use crate::{
    input::FieldInputStatus, movement::slip::FieldMovementSlipState, quirks,
    simulation::FieldSimulation, vm::FieldVmResource, FieldSceneEntity,
};
use crate::{FieldApply, FieldApplySystems};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCommand, EntityIndex, LineEntityTrigger, LineTriggerUpdate, TriggerRequest,
};
use log::warn;

use super::trigger::{FieldTrigger, FieldTriggerEvaluationMode};

/// Specialized trigger payload for a VM-authored entity line.
#[derive(Component, Debug, Clone)]
pub struct FieldLineEntity {
    /// Field VM entity that owns this trigger line.
    pub entity_index: EntityIndex,
    /// Whether this trigger line enables slip state while the player is near it.
    pub(crate) slip_enabled: bool,
}

/// Applies line-trigger geometry updates.
///
/// Each field VM entity owns at most a single line trigger, so an incoming message
/// updates the existing trigger for that entity index in place as its
/// [`LineTriggerUpdate`] selects; only the first message for an entity spawns a
/// new trigger.
pub(super) fn field_line_entity_apply_line_trigger(
    mut commands: Commands,
    mut line_trigger_messages: MessageReader<FieldScript<EntityCommand>>,
    mut existing_lines: Query<(&mut FieldLineEntity, &mut FieldTrigger)>,
) {
    for (entity_index, update, start_position, end_position) in line_trigger_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            EntityCommand::SetLineTrigger {
                entity,
                update,
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
            } => Some((
                entity,
                update,
                Vec3::new(f32::from(*x1), f32::from(*y1), f32::from(*z1)),
                Vec3::new(f32::from(*x2), f32::from(*y2), f32::from(*z2)),
            )),
            _ => None,
        })
    {
        if let Some((_, mut trigger)) = existing_lines
            .iter_mut()
            .find(|(line, _)| line.entity_index == *entity_index)
        {
            match update {
                LineTriggerUpdate::Define => trigger.replace_line(start_position, end_position),
                LineTriggerUpdate::Move => {
                    trigger.line.start = start_position;
                    trigger.line.end = end_position;
                }
            }
            continue;
        }

        commands.spawn((
            FieldSceneEntity::new(),
            FieldLineEntity {
                entity_index: entity_index.clone(),
                slip_enabled: false,
            },
            FieldTrigger::from_points(
                start_position,
                end_position,
                FieldTriggerEvaluationMode::SkipWhileJumpOrLadder,
            ),
        ));
    }
}

/// Applies line-trigger enable changes from script commands.
///
/// Runs after line-trigger geometry creation in script command application. The
/// value stays authoritative until a later line-trigger enable command changes the same
/// entity-owned trigger.
pub(super) fn field_line_entity_apply_enabled(
    mut enabled_messages: MessageReader<FieldScript<EntityCommand>>,
    mut line_entities: Query<(&FieldLineEntity, &mut FieldTrigger)>,
) {
    for (entity_index, enabled) in
        enabled_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                EntityCommand::SetLineTriggerEnabled { entity, enabled } => {
                    Some((entity, *enabled))
                }
                _ => None,
            })
    {
        let mut found = false;
        for (line_entity, mut trigger) in line_entities.iter_mut() {
            if line_entity.entity_index == *entity_index {
                trigger.enabled = enabled;
                found = true;
            }
        }

        if !found {
            warn!(
                "Failed to set line trigger enabled={} because no line trigger matches entity index {}",
                enabled, entity_index
            );
        }
    }
}

/// Emits VM line-trigger requests from the shared evaluated trigger state.
///
/// Runs after [`super::trigger::field_trigger_evaluate`] in the fixed field frame.
/// Movement-driven requests require player movement input. Stationary near,
/// enter, and leave requests continue during VM movement lock except on fields
/// selected by [`quirks::line::suppresses_stationary_updates`]. Debug input
/// capture suppresses every request.
pub(super) fn field_line_entity_detect_triggers(
    input: Res<FixedPlayerInput>,
    input_status: Res<FieldInputStatus>,
    line_entities: Query<(&FieldLineEntity, &FieldTrigger)>,
    field_vm: Res<FieldVmResource>,
    mut simulation: ResMut<FieldSimulation>,
    mut slip_state: ResMut<FieldMovementSlipState>,
) {
    let player_movement_allowed = input_status.player_movement_allowed();
    let movement_control_enabled = input_status.movement_control_enabled();
    let debug_input_captured = !input_status.vm_input_allowed();
    let stationary_updates_suppressed = quirks::line::suppresses_stationary_updates(
        field_vm.field_name(),
        movement_control_enabled,
    );
    let confirm_pressed = player_movement_allowed && input.was_pressed(InputButton::Ok);
    slip_state.active = false;

    if debug_input_captured || stationary_updates_suppressed {
        return;
    }

    for (line_entity, trigger) in line_entities.iter() {
        if player_movement_allowed && line_entity.slip_enabled && trigger.state.inside_radius {
            slip_state.active = true;
        }

        if player_movement_allowed && trigger.state.crossed_line_side {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Cross,
            });
        }

        if trigger.state.entered_radius {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Enter,
            });
        }

        if trigger.state.left_radius {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Leave,
            });
        }

        if trigger.state.inside_radius {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Near,
            });
        }

        if player_movement_allowed && trigger.state.aligned && trigger.state.movement_attempted {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Contact,
            });
        }

        if trigger.state.aligned && confirm_pressed {
            simulation.trigger(TriggerRequest::Line {
                entity: line_entity.entity_index.clone(),
                trigger: LineEntityTrigger::Talk,
            });
        }
    }
}

/// Registers line-trigger messages and apply systems.
pub(super) struct FieldLineEntityPlugin;

impl Plugin for FieldLineEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FieldApply,
            field_line_entity_apply_line_trigger.in_set(FieldApplySystems::DefineEntities),
        )
        .add_systems(
            FieldApply,
            field_line_entity_apply_enabled.in_set(FieldApplySystems::Apply),
        );
    }
}
