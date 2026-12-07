//! Schedules automatic battle turns and applies live selection policy.
//!
//! ATB readiness becomes ordinary pending work. Selection consumes that placeholder,
//! queues script or forced weapon commands, and releases an empty turn's gauge.
//! Formation scripts run after selection has produced its outputs.

use super::{
    catalog::SceneActions,
    formation,
    output::{AiOutput, AiOutputs, ScheduledOutput},
    runtime::{self, AiFault, AiRuntime},
};
use crate::{
    combatant::{
        enemy::EnemyMember,
        party::PartyMember,
        state::{ActorFlags, AiActor},
        status::StatusState,
        ActorIdentity,
    },
    status::control,
    turn::{
        atb::{AtbGauge, AtbState},
        clock::TimerHolds,
        command::{
            ActiveCommand, BattleCommand, PendingCommands, QueuedCommand, QueuedWork,
            SchedulingClass, PENDING_CAPACITY,
        },
        ready::ReadyActors,
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_vm_battle::{actor::ActorMask, host::ActionRequest};

/// Admits automatic turn selection in [`FixedUpdate`] after ATB.
///
/// Pause and phase holds retain automatic readiness without admitting ordinary work.
/// Settled [`StatusEffect::Confusion`] or [`StatusEffect::Berserk`] transfers
/// ready party actors from manual selection, so the command window of an actor
/// that an action confuses stays open until that action ends.
pub(crate) fn advance(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots =
            world.query_filtered::<Entity, (With<AiRuntime>, With<AiOutputs>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused || holds.phase.any())
        {
            return Ok(());
        }
        let mut actors = world.query::<(&ActorIdentity, &StatusState)>();
        let forced: Vec<_> = actors
            .iter(world)
            .filter(|(_, statuses)| {
                statuses.settled.contains(&StatusEffect::Confusion)
                    || statuses.settled.contains(&StatusEffect::Berserk)
            })
            .map(|(identity, _)| identity.id)
            .collect();
        let mut ready = world
            .get_mut::<ReadyActors>(root)
            .context("AI readiness is absent")?;
        let selected: Vec<_> = ready
            .player
            .iter()
            .filter(|id| forced.contains(id))
            .cloned()
            .collect();
        ready.player.retain(|id| !forced.contains(id));
        ready.automatic.extend(selected);
        loop {
            let pending = world
                .get::<PendingCommands>(root)
                .context("AI command queue is absent")?;
            let count =
                pending.lanes.iter().map(|lane| lane.len()).sum::<usize>() + pending.deferred.len();
            if count >= PENDING_CAPACITY {
                break;
            }
            let actor = world
                .get::<ReadyActors>(root)
                .context("AI readiness is absent")?
                .automatic
                .front()
                .cloned();
            let Some(actor) = actor else {
                break;
            };
            let mut actors = world.query::<(Entity, &ActorIdentity, &AiActor)>();
            let entity = actors
                .iter(world)
                .find_map(|(entity, identity, _)| (identity.id == actor).then_some(entity));
            world
                .get_mut::<ReadyActors>(root)
                .context("AI readiness disappeared")?
                .automatic
                .pop_front();
            let Some(entity) = entity else {
                continue;
            };
            world
                .get_mut::<AtbState>(entity)
                .context("AI actor gauge is absent")?
                .gauge = AtbGauge::Committed;
            world
                .get_mut::<ActorFlags>(entity)
                .context("AI actor flags are absent")?
                .defending = false;
            let class = SchedulingClass::ORDINARY.clone();
            world
                .get_mut::<PendingCommands>(root)
                .context("AI command queue disappeared")?
                .lanes
                .get_mut(usize::from(&class))
                .context("AI turn scheduling lane is absent")?
                .push_back(QueuedWork::Command(QueuedCommand {
                    actor,
                    command: BattleCommand::AiTurn,
                    class,
                    reservation: None,
                    mimed: false,
                    controller: None,
                    follow: false,
                    quadra: None,
                }));
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}

/// Executes a selected AI turn in [`FixedUpdate`] before command preparation.
///
/// Settled [`StatusEffect::Manipulate`] skips selection. Enemy policy replaces main
/// selection during [`StatusEffect::Silence`] or [`StatusEffect::Berserk`]. After
/// an empty selection the turn ends on the selector's next pass. Forced party
/// turns select their weapon command. Removal before selection restores manual readiness.
pub(crate) fn choose(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world.query_filtered::<Entity, (With<AiRuntime>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused)
        {
            return Ok(());
        }
        let selected = world
            .get::<ActiveCommand>(root)
            .and_then(|active| active.current.as_ref())
            .is_some_and(|execution| matches!(execution.queued.command, BattleCommand::AiTurn));
        if !selected {
            return Ok(());
        }
        let execution = world
            .get_mut::<ActiveCommand>(root)
            .context("AI active command disappeared")?
            .current
            .take()
            .context("AI turn disappeared")?;
        let mut actors = world.query::<(Entity, &ActorIdentity, &AiActor)>();
        let (entity, lane) = actors
            .iter(world)
            .find_map(|(entity, identity, lane)| {
                (identity.id == execution.queued.actor).then_some((entity, lane.slot))
            })
            .context("AI selecting actor disappeared")?;
        let before = world
            .get::<AiOutputs>(root)
            .context("AI outputs disappeared")?
            .pending
            .len();
        let statuses = world
            .get::<StatusState>(entity)
            .context("AI selecting actor statuses are absent")?;
        let manipulated = statuses.settled.contains(&StatusEffect::Manipulate);
        let party_command = world.get::<PartyMember>(entity).and_then(|member| {
            (statuses.settled.contains(&StatusEffect::Confusion)
                || statuses.settled.contains(&StatusEffect::Berserk))
            .then(|| control::party_command(member, statuses))
        });
        if let Some(command) = party_command {
            let queued = QueuedCommand {
                actor: execution.queued.actor,
                command,
                class: execution.queued.class,
                reservation: None,
                mimed: false,
                controller: None,
                follow: false,
                quadra: None,
            };
            world
                .get_mut::<PendingCommands>(root)
                .context("AI command queue disappeared")?
                .lanes
                .get_mut(usize::from(&queued.class))
                .context("Forced party scheduling lane is absent")?
                .push_back(QueuedWork::Command(queued));
            formation::flush(world, root)?;
            return Ok(());
        }
        if world.get::<PartyMember>(entity).is_some()
            && world
                .get::<ActorFlags>(entity)
                .is_some_and(|flags| !flags.ai_controlled)
        {
            let mut gauge = world
                .get_mut::<AtbState>(entity)
                .context("Party gauge is absent")?;
            if gauge.gauge == AtbGauge::Committed {
                gauge.gauge = AtbGauge::Ready;
            }
            world
                .get_mut::<ReadyActors>(root)
                .context("Party readiness is absent")?
                .player
                .push_back(execution.queued.actor);
            return Ok(());
        }
        let policy = world.get::<EnemyMember>(entity).and_then(|enemy| {
            world
                .get::<SceneActions>(root)
                .and_then(|actions| actions.turn_policies.get(usize::from(enemy.group)))
        });
        let forced_attack = policy.and_then(|policy| {
            (statuses.current.contains(&StatusEffect::Berserk)
                || (statuses.current.contains(&StatusEffect::Silence)
                    && !policy.select_while_silenced))
                .then_some(policy.default_attack)
        });
        if !manipulated {
            if let Some(attack) = forced_attack {
                ensure!(before < PENDING_CAPACITY, "AI output capacity is exhausted");
                // Forced turns retain last-target history; targeting fills the empty request.
                world
                    .get_mut::<AiOutputs>(root)
                    .context("AI outputs disappeared")?
                    .pending
                    .push_back(ScheduledOutput {
                        class: SchedulingClass::try_from(2)?,
                        output: AiOutput::Action(ActionRequest {
                            actor: lane,
                            targets: ActorMask::from(0),
                            command: 0x20,
                            attack,
                        }),
                    });
            } else if world
                .get::<ActorFlags>(entity)
                .is_some_and(|flags| flags.ai_controlled)
            {
                runtime::invoke(world, root, &lane, 1, SchedulingClass::try_from(2)?)?;
            }
        }
        formation::flush(world, root)?;
        Ok(())
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}
