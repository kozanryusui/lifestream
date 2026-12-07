//! Selects pending commands and resumes actor-status deferrals.
//!
//! Fixed selection cancels work whose acting entity disappeared or died,
//! returns unconsumed items and resumes commands when timer rates become positive.
//! The scene root owns selected mechanics until resolution releases them.

use super::{
    atb::{increment, AtbState},
    clock::{TimerHolds, TimerPolicy},
    command::{
        ActiveCommand, BattleCommand, CommandExecution, CommandPhase, PendingCommands,
        QueuedCommand, QueuedWork, SchedulingClass, TurnOwner, PENDING_CAPACITY,
    },
    ready::ReadyActors,
};
use crate::action::target::TargetingPolicy;
use crate::ai::{output::AiOutputs, runtime::AiFault};
use crate::combatant::{
    party::PartyMember,
    state::{AiActor, CombatStats},
    status::StatusState,
    ActorId, ActorIdentity,
};
use crate::inventory::BattleInventory;
use crate::message::ActiveMessage;
use crate::status::control;

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use std::mem::take;

/// Returns any item unit still owned by a cancelled command and reports its Manipulate controller.
///
/// The caller empties the controller's gauge, because the cancelled attack consumed its turn.
fn cancel(mut command: QueuedCommand, inventory: &mut BattleInventory) -> Option<ActorId> {
    if let Some(reservation) = command.reservation.take() {
        inventory.release(reservation);
    }
    command.controller
}

/// Ends the turn of the remembered owner and remembers `next`.
///
/// The owner's gauge empties unless it still has a turn command (class 5 or 6)
/// waiting, in a lane or deferred. A turn command of the remembered owner keeps
/// its turn open.
fn end_turn(
    owner: &mut TurnOwner,
    next: Option<ActorId>,
    pending: &PendingCommands,
    actors: &mut Query<(
        &ActorIdentity,
        &AiActor,
        &CombatStats,
        &StatusState,
        &mut AtbState,
    )>,
) {
    if owner.0 == next {
        return;
    }
    if let Some(previous) = owner.0.take() {
        let turn_left = pending
            .lanes
            .iter()
            .skip(5)
            .flatten()
            .filter_map(|work| match work {
                QueuedWork::Command(command) => Some(command),
                _ => None,
            })
            .chain(
                pending
                    .deferred
                    .iter()
                    .filter(|command| usize::from(&command.class) > 4),
            )
            .any(|command| *command.controller.as_ref().unwrap_or(&command.actor) == previous);
        if !turn_left {
            if let Some((.., mut gauge)) = actors
                .iter_mut()
                .find(|(identity, ..)| identity.id == previous)
            {
                gauge.gauge.end_turn();
            }
        }
    }
    owner.0 = next;
}

/// Retires invalid work and selects eligible work in [`FixedUpdate`] after admission.
///
/// Resolved commands retain playback ownership through source death; queued and
/// unresolved commands still cancel when their scheduling class requires a live actor.
/// [`StatusEffect::Berserk`] replaces ordinary party commands before cost preparation.
pub(crate) fn select(
    mut scenes: Query<(
        &mut PendingCommands,
        &mut ActiveCommand,
        &mut ActiveMessage,
        &mut BattleInventory,
        &mut ReadyActors,
        &TimerPolicy,
        &TargetingPolicy,
        &TimerHolds,
        &mut TurnOwner,
        Option<&AiOutputs>,
    )>,
    mut actors: Query<(
        &ActorIdentity,
        &AiActor,
        &CombatStats,
        &StatusState,
        &mut AtbState,
    )>,
    party: Query<(&ActorIdentity, &PartyMember)>,
) {
    let Ok((
        mut pending,
        mut active,
        mut message,
        mut inventory,
        mut ready,
        policy,
        targeting,
        holds,
        mut owner,
        outputs,
    )) = scenes.single_mut()
    else {
        return;
    };
    let pending = &mut *pending;
    // Readiness ends when a Death entry takes effect, after the killing action's playback.
    let live = |id: &ActorId| {
        actors.iter().any(|(identity, _, _, statuses, _)| {
            identity.id == *id && !statuses.settled.contains(&StatusEffect::Death)
        })
    };
    ready.player.retain(|id| live(id));
    ready.automatic.retain(|id| live(id));
    for lane in &mut pending.lanes {
        let count = lane.len();
        for _ in 0..count {
            let Some(work) = lane.pop_front() else {
                break;
            };
            let QueuedWork::Command(command) = work else {
                lane.push_back(work);
                continue;
            };
            let Some((_, _, _, statuses, mut gauge)) = actors
                .iter_mut()
                .find(|(identity, ..)| identity.id == command.actor)
            else {
                if let Some(controller) = cancel(command, &mut inventory) {
                    if let Some((.., mut gauge)) = actors
                        .iter_mut()
                        .find(|(identity, ..)| identity.id == controller)
                    {
                        gauge.gauge.end_turn();
                    }
                }
                continue;
            };
            if usize::from(&command.class) > 0 && statuses.settled.contains(&StatusEffect::Death) {
                if usize::from(&command.class) > 4 {
                    gauge.gauge.end_turn();
                }
                if let Some(controller) = cancel(command, &mut inventory) {
                    if let Some((.., mut gauge)) = actors
                        .iter_mut()
                        .find(|(identity, ..)| identity.id == controller)
                    {
                        gauge.gauge.end_turn();
                    }
                }
            } else {
                lane.push_back(QueuedWork::Command(command));
            }
        }
    }
    let deferred = take(&mut pending.deferred);
    for command in deferred {
        let Some((_, ai, stats, statuses, mut gauge)) = actors
            .iter_mut()
            .find(|(identity, ..)| identity.id == command.actor)
        else {
            if let Some(controller) = cancel(command, &mut inventory) {
                if let Some((.., mut gauge)) = actors
                    .iter_mut()
                    .find(|(identity, ..)| identity.id == controller)
                {
                    gauge.gauge.end_turn();
                }
            }
            continue;
        };
        if statuses.settled.contains(&StatusEffect::Death) {
            gauge.gauge.end_turn();
            if let Some(controller) = cancel(command, &mut inventory) {
                if let Some((.., mut gauge)) = actors
                    .iter_mut()
                    .find(|(identity, ..)| identity.id == controller)
                {
                    gauge.gauge.end_turn();
                }
            }
        } else if increment(
            policy,
            usize::from(&ai.slot),
            stats,
            &statuses.settled,
            targeting.captivity_mode,
        ) == 0
        {
            pending.deferred.push(command);
        } else if let Some(lane) = pending.lanes.get_mut(usize::from(&command.class)) {
            lane.push_back(QueuedWork::Command(command));
        }
    }
    if let Some(execution) = &active.current {
        let command = &execution.queued;
        let alive = actors.iter().any(|(identity, _, _, statuses, _)| {
            identity.id == command.actor
                && (command.class == SchedulingClass::REACTION
                    || matches!(execution.phase, CommandPhase::Resolved(_))
                    || !statuses.current.contains(&StatusEffect::Death))
        });
        if !alive {
            if let Some(execution) = active.current.take() {
                let command = execution.queued;
                if let Some((_, _, _, _, mut gauge)) = actors
                    .iter_mut()
                    .find(|(identity, ..)| identity.id == command.actor)
                {
                    gauge.gauge.end_turn();
                }
                if let Some(controller) = cancel(command, &mut inventory) {
                    if let Some((.., mut gauge)) = actors
                        .iter_mut()
                        .find(|(identity, ..)| identity.id == controller)
                    {
                        gauge.gauge.end_turn();
                    }
                }
            }
        }
    }
    if holds.paused
        || active.current.is_some()
        || message.selected.is_some()
        || message.waiting.is_some()
        || message.pending.len() >= PENDING_CAPACITY
    {
        return;
    }
    // Phase holds and a decided battle allow class 0 work; ordinary selection
    // admits classes 0 through 6.
    let ceiling = if holds.phase.any() || holds.decided {
        1
    } else {
        7
    };
    for lane_index in 0..ceiling {
        let Some(lane) = pending.lanes.get_mut(lane_index) else {
            break;
        };
        while let Some(work) = lane.pop_front() {
            let mut command = match work {
                QueuedWork::Message(selected) => {
                    message.selected = Some(selected);
                    return;
                }
                QueuedWork::WaitMessages(waiting) => {
                    message.waiting = Some(waiting);
                    return;
                }
                QueuedWork::Command(command) => command,
            };
            let Some((_, ai, stats, statuses, _)) = actors
                .iter()
                .find(|(identity, ..)| identity.id == command.actor)
            else {
                if let Some(controller) = cancel(command, &mut inventory) {
                    if let Some((.., mut gauge)) = actors
                        .iter_mut()
                        .find(|(identity, ..)| identity.id == controller)
                    {
                        gauge.gauge.end_turn();
                    }
                }
                continue;
            };
            if lane_index > 4
                && increment(
                    policy,
                    usize::from(&ai.slot),
                    stats,
                    &statuses.settled,
                    targeting.captivity_mode,
                ) == 0
            {
                pending.deferred.push(command);
            } else {
                if lane_index > 4
                    && !matches!(command.command, BattleCommand::AiTurn)
                    && statuses.current.contains(&StatusEffect::Berserk)
                {
                    if let Some((_, member)) = party
                        .iter()
                        .find(|(identity, _)| identity.id == command.actor)
                    {
                        // Berserk replaces ordinary work before preparation can spend its costs.
                        if let Some(reservation) = command.reservation.take() {
                            inventory.release(reservation);
                        }
                        command.command = control::party_command(member, statuses);
                        command.quadra = None;
                        command.mimed = false;
                    }
                }
                if lane_index > 4 {
                    let next = command.controller.unwrap_or(command.actor);
                    end_turn(&mut owner, Some(next), pending, &mut actors);
                }
                active.current = Some(CommandExecution {
                    queued: command,
                    phase: CommandPhase::Selected,
                });
                return;
            }
        }
    }
    // A pass without work ends the open turn. AI outputs that wait to enter the
    // lanes count as work.
    if outputs.is_none_or(|outputs| outputs.pending.is_empty()) {
        end_turn(&mut owner, None, pending, &mut actors);
    }
}

/// Consumes selected item ownership in [`FixedUpdate`] after [`select`].
///
/// A retained [`AiFault`] preserves the command's unconsumed reservation.
pub(crate) fn prepare(
    mut scenes: Query<(&mut ActiveCommand, &mut BattleInventory, &TimerHolds), Without<AiFault>>,
) {
    let Ok((mut active, mut inventory, holds)) = scenes.single_mut() else {
        return;
    };
    if holds.paused {
        return;
    }
    if let Some(execution) = &mut active.current {
        if let Some(reservation) = execution.queued.reservation.take() {
            inventory.consume(reservation);
        }
    }
}

/// Releases [`BattleCommand::Defend`] readiness after [`prepare`] in [`FixedUpdate`].
///
/// The actor's defense flag remains active until another ordinary command is accepted.
/// A retained [`AiFault`] preserves selected command ownership.
pub(crate) fn finish_defend(
    mut scenes: Query<(&mut ActiveCommand, &TimerHolds), Without<AiFault>>,
) {
    let Ok((mut active, holds)) = scenes.single_mut() else {
        return;
    };
    if holds.paused {
        return;
    }
    if active
        .current
        .as_ref()
        .is_some_and(|execution| matches!(execution.queued.command, BattleCommand::Defend))
    {
        // The selector ends the Defend turn on its next pass.
        active.current = None;
    }
}
