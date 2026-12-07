//! Dispatches actor reactions after fixed hit resolution.
//!
//! The scene retains the last dispatched action to prevent repeated script
//! effects while playback owns the command. Reactions read the committed roster,
//! publish attacker history and run in actor-lane order. Death entry latches on
//! the actor until its status-transition owner permits another entry.

use super::{
    context, formation,
    history::AiHistory,
    host::CombatHost,
    output::AiOutputs,
    runtime::{self, AiFault, AiRuntime},
};
use crate::combatant::status::StatusSet;
use crate::{
    action::{
        reaction::{ReactionQueue, ReactionTrigger, SecondaryReaction},
        result::{ActionId, ResolvedActions},
    },
    combatant::{
        state::{ActorFlags, AiActor},
        status::StatusState,
        ActorId, ActorIdentity,
    },
    status::periodic::PeriodicDeaths,
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, CommandPhase, SchedulingClass},
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_battle::{
    actor::{ActorMask, ActorSlot},
    host::{ActionRequest, BattleHost},
};
use std::mem::take;

/// Retains reaction dispatch progress while action playback owns the command.
#[derive(Component, Default)]
pub(crate) struct AiDispatch {
    /// Last resolution identity dispatched; remains authoritative through playback.
    action: Option<ActionId>,
}

/// Resolves a scene actor identity into its live entity and script lane.
fn actor(world: &mut World, id: &ActorId) -> Option<(Entity, ActorSlot)> {
    let mut actors = world.query::<(Entity, &ActorIdentity, &AiActor)>();
    actors
        .iter(world)
        .find_map(|(entity, identity, ai)| (identity.id == *id).then_some((entity, ai.slot)))
}

/// Dispatches a death script after latching entry and publishing attacker history.
///
/// A zero source mask represents self-death. Forced presentation queues enemy
/// disappearance even when the script emits no action; actor death resistance
/// suppresses that request. The latch prevents repeated entry until revival.
///
/// Without forced presentation, the death script owns the death presentation
/// when it queues an action or the actor is death immune.
/// Every pending hit against the actor then defers its Death-qualified
/// disappearance, including the hits of later passes that resolved with the
/// action. The resistance check also runs while the latch is set.
fn death(
    world: &mut World,
    root: Entity,
    entity: Entity,
    lane: &ActorSlot,
    source_mask: u16,
    force_presentation: bool,
) -> Result<()> {
    let mut flags = world
        .get_mut::<ActorFlags>(entity)
        .context("AI reaction flags are absent")?;
    let mut scripted = false;
    if !flags.death_entry_ran {
        flags.death_entry_ran = true;
        world
            .get_mut::<AiHistory>(entity)
            .context("AI reaction history is absent")?
            .successful = source_mask;
        let before = world
            .get::<AiOutputs>(root)
            .context("AI outputs are absent")?
            .pending
            .len();
        runtime::invoke(world, root, lane, 3, SchedulingClass::try_from(0)?)?;
        let after = world
            .get::<AiOutputs>(root)
            .context("AI outputs disappeared")?
            .pending
            .len();
        if force_presentation || before != after {
            if world
                .get::<ActorFlags>(entity)
                .is_some_and(|flags| !flags.death_immune)
            {
                CombatHost {
                    world,
                    root,
                    class: SchedulingClass::try_from(0)?,
                }
                .queue_action(ActionRequest {
                    actor: *lane,
                    targets: ActorMask::from(1u16 << usize::from(lane)),
                    command: 0x25,
                    attack: 0,
                })?;
            }
            scripted = true;
        }
    }
    scripted |= world
        .get::<ActorFlags>(entity)
        .is_some_and(|flags| flags.death_immune);
    if scripted && !force_presentation {
        let target = world
            .get::<ActorIdentity>(entity)
            .context("AI reaction identity is absent")?
            .id;
        let mut actions = world
            .get_mut::<ResolvedActions>(root)
            .context("AI resolved actions are absent")?;
        for result in actions
            .pending
            .iter_mut()
            .filter_map(|action| action.outcome.as_mut().ok())
        {
            for hit in result
                .groups
                .iter_mut()
                .flat_map(|group| group.hits.iter_mut())
                .filter(|hit| hit.target == target)
            {
                hit.final_death = false;
            }
        }
    }
    Ok(())
}

/// Runs periodic self-death scripts before command admission in [`FixedUpdate`].
///
/// HP commit supplies actor identities; this owner consumes them before invocation
/// so a fault cannot repeat a death script. Formation work flushes after the batch.
pub(crate) fn dispatch_periodic(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world
            .query_filtered::<Entity, (With<AiRuntime>, With<PeriodicDeaths>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused)
        {
            return Ok(());
        }
        let pending = take(
            &mut world
                .get_mut::<PeriodicDeaths>(root)
                .context("periodic deaths are absent")?
                .pending,
        );
        if pending.is_empty() {
            return Ok(());
        }
        let mut actors: Vec<_> = pending.iter().filter_map(|id| actor(world, id)).collect();
        actors.sort_by_key(|(_, lane)| usize::from(lane));
        for (entity, lane) in actors {
            death(world, root, entity, &lane, 0, true)?;
        }
        formation::flush(world, root)
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}

/// Runs reactions in [`FixedUpdate`] after resolution and before playback.
pub(crate) fn dispatch(world: &mut World) {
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
        let Some(CommandPhase::Resolved(id)) = world
            .get::<ActiveCommand>(root)
            .and_then(|active| active.current.as_ref())
            .map(|execution| &execution.phase)
        else {
            return Ok(());
        };
        let id = *id;
        let progress = world
            .get::<AiDispatch>(root)
            .context("AI dispatch progress is absent")?;
        if progress.action.as_ref() == Some(&id) {
            return Ok(());
        }
        let definition = world
            .get::<ResolvedActions>(root)
            .context("AI resolved actions are absent")?
            .pending
            .iter()
            .find(|action| action.id == id)
            .and_then(|action| action.outcome.as_ref().ok())
            .map(|result| result.definition.clone());
        world
            .get_mut::<AiDispatch>(root)
            .context("AI dispatch progress disappeared")?
            .action = Some(id);
        let Some(definition) = definition else {
            return formation::flush(world, root);
        };
        context::resolved(world, root, &definition)?;
        loop {
            let mut reactions = world
                .get_mut::<ReactionQueue>(root)
                .context("AI reactions are absent")?;
            if !reactions
                .pending
                .front()
                .is_some_and(|request| request.action == id)
            {
                break;
            }
            let Some(request) = reactions.pending.pop_front() else {
                break;
            };
            let Some((entity, lane)) = actor(world, &request.target) else {
                continue;
            };
            let source_mask =
                actor(world, &request.source).map_or(0, |(_, source)| 1u16 << usize::from(&source));
            match request.trigger {
                ReactionTrigger::Death => {
                    death(
                        world,
                        root,
                        entity,
                        &lane,
                        if request.source == request.target {
                            0
                        } else {
                            source_mask
                        },
                        false,
                    )?;
                }
                ReactionTrigger::Successful { secondary } => {
                    if world.get::<StatusState>(entity).is_some_and(|statuses| {
                        statuses.current.intersects(&StatusSet::REACTION_BLOCKING)
                    }) {
                        continue;
                    }
                    world
                        .get_mut::<AiHistory>(entity)
                        .context("AI reaction history is absent")?
                        .successful = source_mask;
                    runtime::invoke(world, root, &lane, 2, SchedulingClass::try_from(0)?)?;
                    if let Some(secondary) = secondary {
                        let mut history = world
                            .get_mut::<AiHistory>(entity)
                            .context("AI reaction history disappeared")?;
                        let kind = match secondary {
                            SecondaryReaction::DarknessSensitive => {
                                history.flag_clear = source_mask;
                                4
                            }
                            SecondaryReaction::Ordinary => {
                                history.flag_set = source_mask;
                                5
                            }
                        };
                        runtime::invoke(world, root, &lane, kind, SchedulingClass::try_from(0)?)?;
                    }
                }
            }
        }
        formation::flush(world, root)
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Dispatch);
    }
}
