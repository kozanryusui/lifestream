//! Dispatches the reactions to a resolved action.
//!
//! Odin's killed enemy recipients and every enemy recipient of a pursuit take
//! no AI reactions. Each remaining actor in lane order receives its reaction
//! request; an enemy's first death credits a kill to the acting party member,
//! and party materia answer enemy actions with Final Attack and counters.
//! A pass that another pass of the same action follows holds its requests; the
//! last pass merges them and dispatches once per actor.

use super::{ActorData, ResolveParams, Scene};
use super::{ActorDataItem, ActorDataReadOnlyItem};
use crate::combatant::status::StatusSet;
use crate::{
    action::{
        reaction::{self, ReactionQueue, ReactionTrigger},
        result::{ActionId, ActionResult, FollowUp},
        trigger::{self, TriggerContext},
    },
    combatant::ActorId,
    turn::command::{QueuedCommand, QueuedWork},
};
use lifestream_state::character_state::TriggerOccasion;

use bevy::prelude::*;
use lifestream_formats::{battle::action::AdditionalEffect, StatusEffect};

/// Queues the reaction requests and party materia triggers of a resolved action.
///
/// `more_passes` reports that a later pass of the same action follows; each
/// actor then holds its request until the last pass, so it reacts once.
pub(super) fn dispatch(
    actors: &mut Query<ActorData>,
    params: &mut ResolveParams,
    scene: &mut Scene,
    reactions: &mut ReactionQueue,
    id: &ActionId,
    queued: &QueuedCommand,
    result: &ActionResult,
    more_passes: bool,
) {
    let ResolveParams {
        ref catalog,
        ref mut limits,
        ref mut rewards,
        ref mut triggers,
        ..
    } = *params;
    let Scene {
        ref mut inventory,
        ref mut random,
        ref mut pending,
        ..
    } = *scene;
    // Odin's successful enemy recipients and every enemy recipient of a pursuit
    // take no AI reactions, including death scripts, until they are revived.
    let odin = result
        .definition
        .additional
        .as_ref()
        .is_some_and(|additional| matches!(additional, AdditionalEffect::OdinSword));
    let mut ignored: Vec<&ActorId> = Vec::new();
    if odin {
        ignored.extend(
            result
                .groups
                .iter()
                .flat_map(|group| &group.hits)
                .filter(|hit| {
                    !hit.before.statuses.contains(&StatusEffect::Death)
                        && hit.after.statuses.contains(&StatusEffect::Death)
                })
                .map(|hit| &hit.target),
        );
    }
    if let Some(FollowUp {
        quiet: true,
        targets,
        ..
    }) = &result.follow_up
    {
        ignored.extend(targets);
    }
    for ActorDataItem {
        identity,
        ai,
        mut relations,
        ..
    } in actors.iter_mut()
    {
        if usize::from(&ai.slot) >= 4 && ignored.contains(&&identity.id) {
            relations.ignored = true;
        }
    }
    let source_enemy = actors
        .iter()
        .any(|ActorDataReadOnlyItem { identity, ai, .. }| {
            identity.id == queued.actor && usize::from(&ai.slot) >= 4
        });
    let source_entity = actors
        .iter()
        .find(|ActorDataReadOnlyItem { identity, .. }| identity.id == queued.actor)
        .map(|ActorDataReadOnlyItem { entity, .. }| entity);
    let coin = trigger::coin_amount(
        actors
            .iter()
            .filter(
                |ActorDataReadOnlyItem {
                     ai,
                     status: statuses,
                     flags,
                     ..
                 }| {
                    usize::from(&ai.slot) >= 4
                        && flags.targetable
                        && !statuses.current.contains(&StatusEffect::Death)
                },
            )
            .map(|ActorDataReadOnlyItem { vitals, .. }| &vitals.0),
    );
    let mut roster: Vec<_> = actors
        .iter()
        .filter(|ActorDataReadOnlyItem { relations, .. }| !relations.excluded)
        .map(
            |ActorDataReadOnlyItem {
                 entity,
                 identity,
                 ai,
                 relations,
                 status: statuses,
                 flags,
                 ..
             }| {
                (
                    usize::from(&ai.slot),
                    entity,
                    &identity.id,
                    statuses,
                    flags,
                    relations.ignored,
                )
            },
        )
        .collect();
    roster.sort_by_key(|(lane, ..)| *lane);
    let mut context = TriggerContext {
        catalog: catalog.as_deref(),
        inventory,
        random: &mut random.rng,
        coin,
    };
    // Slash passes, reel strikes, follow-up attacks and Quadra Magic casts are
    // passes of one action, so each actor reacts once, after the last pass.
    if usize::from(&queued.class) >= 2 {
        reactions.reacted = vec![queued.actor];
    }
    for (_, entity, target, statuses, flags, ignored) in roster {
        let collected = reaction::collect(id, &queued.actor, target, result);
        let held = reactions
            .held
            .iter()
            .position(|request| request.target == *target)
            .map(|index| reactions.held.swap_remove(index));
        if more_passes {
            reactions.held.extend(reaction::merge(held, collected, id));
            continue;
        }
        let Some(request) = reaction::merge(held, collected, id) else {
            continue;
        };
        // An actor that already reacted in this chain does not react to a successful hit again.
        if matches!(request.trigger, ReactionTrigger::Successful { .. }) {
            if reactions.reacted.contains(target) {
                continue;
            }
            reactions.reacted.push(*target);
        }
        // An enemy's first death credits a kill to the party member whose action caused it.
        if matches!(request.trigger, ReactionTrigger::Death) {
            if let Ok(mut enemy) = rewards.get_mut(entity) {
                if !enemy.kill_credited {
                    enemy.kill_credited = true;
                    if let Some(Ok(mut gauge)) = source_entity.map(|source| limits.get_mut(source))
                    {
                        gauge.kills = gauge.kills.saturating_add(1);
                    }
                }
            }
        }
        // Ignored enemies keep their kill credit but dispatch no reactions.
        if ignored {
            continue;
        }
        // Party materia answer enemy actions: death fires Final Attack once per death
        // entry, and a reaction-qualifying hit fires counters.
        let occasion = match &request.trigger {
            ReactionTrigger::Death if !flags.death_entry_ran => Some(TriggerOccasion::FinalAttack),
            ReactionTrigger::Successful { secondary: Some(_) }
                if !statuses.current.intersects(&StatusSet::REACTION_BLOCKING)
                    && trigger::ready(&statuses.current, flags) =>
            {
                Some(TriggerOccasion::Counter)
            }
            _ => None,
        };
        if let (true, Some(occasion), Ok(mut triggers)) =
            (source_enemy, occasion, triggers.get_mut(entity))
        {
            for command in trigger::fire(
                &occasion,
                target,
                Some(&queued.actor),
                &mut triggers.entries,
                &mut context,
            ) {
                let class = usize::from(&command.class);
                if let Some(lane) = pending.lanes.get_mut(class) {
                    lane.push_back(QueuedWork::Command(command));
                }
            }
        }
        reactions.pending.push_back(request);
    }
    // Held requests of actors that left the roster lapse with the last pass.
    if !more_passes {
        reactions.held.clear();
    }
}
