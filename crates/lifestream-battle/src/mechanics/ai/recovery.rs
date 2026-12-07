//! Cancels failed AI dispatch boundaries and releases orphaned actor readiness.
//!
//! Producers identify rejected output, selected dispatch or message work on the
//! scene fault. Fixed recovery cancels that boundary and preserves other accepted
//! requests. Resolved actions use presentation cancellation; queued commands and
//! outputs retain their actors' gauge ownership.

use super::{
    formation::PendingFormationScripts,
    output::{AiOutput, AiOutputs},
    runtime::{AiFault, FaultSource},
};
use crate::{
    combatant::{state::AiActor, ActorIdentity},
    inventory::BattleInventory,
    message::ActiveMessage,
    presentation::action::PlaybackFault,
    turn::{
        atb::{AtbGauge, AtbState},
        command::{ActiveCommand, CommandPhase, PendingCommands, QueuedWork},
    },
};

use bevy::prelude::*;
use log::error;

/// Consumes AI faults before presentation recovery in [`FixedUpdate`].
///
/// Recovery runs during pause. It cancels the identified work, returns unconsumed
/// item reservations and releases held gauges with no surviving command, output
/// or message owner. Earlier accepted writes and other requests remain authoritative.
pub(crate) fn recover(
    mut commands: Commands,
    mut scenes: Query<(
        Entity,
        &AiFault,
        &mut ActiveCommand,
        &PendingCommands,
        &mut BattleInventory,
        Option<&mut AiOutputs>,
        Option<&mut PendingFormationScripts>,
        &mut ActiveMessage,
    )>,
    mut actors: Query<(&ActorIdentity, &AiActor, &mut AtbState)>,
) {
    for (root, fault, mut active, pending, mut inventory, mut outputs, formation, mut message) in
        &mut scenes
    {
        error!("Battle AI work aborted: {}", fault.description);
        match fault.source {
            FaultSource::Dispatch => {
                if let Some(mut formation) = formation {
                    formation.mask = 0;
                }
                if let Some(execution) = &active.current {
                    if let CommandPhase::Resolved(action) = &execution.phase {
                        commands.entity(root).insert(PlaybackFault {
                            action: *action,
                            description: fault.description.clone(),
                        });
                    } else if let Some(execution) = active.current.take() {
                        if let Some(reservation) = execution.queued.reservation {
                            inventory.release(reservation);
                        }
                    }
                }
            }
            FaultSource::Output => {
                if let Some(outputs) = &mut outputs {
                    outputs.pending.pop_front();
                }
            }
            FaultSource::Message => message.selected = None,
            FaultSource::MessageBarrier => message.waiting = None,
        }
        for (identity, ai, mut gauge) in &mut actors {
            if gauge.gauge != AtbGauge::Committed {
                continue;
            }
            let owned = active
                .current
                .as_ref()
                .is_some_and(|execution| execution.queued.actor == identity.id)
                || pending
                    .deferred
                    .iter()
                    .any(|queued| queued.actor == identity.id)
                || pending.lanes.iter().flatten().any(|work| match work {
                    QueuedWork::Command(queued) => queued.actor == identity.id,
                    QueuedWork::Message(queued) => queued.source == ai.slot,
                    QueuedWork::WaitMessages(queued) => queued.source == ai.slot,
                })
                || outputs.as_ref().is_some_and(|outputs| {
                    outputs.pending.iter().any(|output| match &output.output {
                        AiOutput::Action(request) => request.actor == ai.slot,
                        AiOutput::Text { request, .. } => request.actor == ai.slot,
                    })
                })
                || message
                    .selected
                    .as_ref()
                    .is_some_and(|selected| selected.source == ai.slot)
                || message
                    .waiting
                    .as_ref()
                    .is_some_and(|waiting| waiting.source == ai.slot);
            if !owned {
                gauge.gauge.end_turn();
            }
        }
        commands.entity(root).remove::<AiFault>();
    }
}
