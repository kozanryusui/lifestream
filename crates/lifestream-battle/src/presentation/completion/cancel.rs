//! Retires presentation whose command or source invocation has been replaced.
//!
//! Command selection remains authoritative for cancellation. Cleanup runs before
//! new action preparation, releases old actor bindings and synchronizes displayed
//! values to live combat state. Scope teardown cancels its pending visual children.

use super::{ChildLease, SourceReaction, SourceReleased};
use crate::mechanics::settle;
use crate::{
    action::{reaction::ReactionQueue, result::ActorReaction},
    actor::{
        appearance::ActorDisplay,
        placement::ActorHome,
        pose::IdlePose,
        program::{self, ActorProgram, ProgramId, ProgramState},
    },
    combatant::{state::LiveVitals, status::StatusState, ActorIdentity},
    presentation::{
        action::{ActionPlayback, ActivePlayback, PlaybackActor, PlaybackFault},
        resources::DisplayedActor,
        reveal::ReactionLease,
        TransformSamples,
    },
    turn::command::{ActiveCommand, CommandPhase},
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Cancels obsolete playback after command selection and before action preparation.
///
/// An unrelated source replacement cancels its command; a replacement after
/// [`SourceReleased`] does not, so the action keeps its visuals. An action-owned terminal
/// reaction supplies the source boundary after replacement. Command cancellation
/// retires its scope after release as well. Matching actor invocations restart
/// idle and restore home placement; newer invocations preserve their state.
/// Live resources and statuses remain authoritative after visual cancellation.
/// Committed deaths whose action owns disappearance finish display eligibility
/// even when cancellation removes the fade before its terminal update, and
/// recipients that the action removes from the battle leave the display.
/// Pending AI reaction requests for the cancelled action retire with its scope.
/// Classes below 5 preserve the actor's ATB readiness.
pub(crate) fn cancel(world: &mut World) {
    let mut roots = world.query::<(Entity, &ActivePlayback)>();
    let Ok((root, active)) = roots.single(world) else {
        return;
    };
    let scope = active.scope;
    let Some(playback) = world.get::<ActionPlayback>(scope) else {
        world.entity_mut(root).remove::<ActivePlayback>();
        return;
    };
    let action = playback.resolved.id;
    let actor = playback.resolved.actor;
    let source = playback.source;
    let removed: Vec<_> = match &playback.resolved.outcome {
        Ok(result) => result.removed.clone(),
        Err(_) => Vec::new(),
    };
    let disappeared: Vec<_> = match &playback.resolved.outcome {
        Ok(result) => result
            .groups
            .iter()
            .flat_map(|group| &group.hits)
            .filter(|hit| {
                matches!(hit.presentation.reaction, ActorReaction::Split)
                    && hit.after.statuses.contains(&StatusEffect::Death)
            })
            .map(|hit| hit.target)
            .collect(),
        Err(_) => Vec::new(),
    };
    let owns_command = world
        .get::<ActiveCommand>(root)
        .and_then(|active| active.current.as_ref())
        .is_some_and(|execution| {
            execution.queued.actor == actor
                && matches!(&execution.phase, CommandPhase::Resolved(id) if *id == action)
        });
    let expected = world
        .get::<SourceReaction>(scope)
        .map_or_else(|| source, |reaction| reaction.program);
    let program = world.get::<ActorProgram>(expected.actor);
    let replaced = program.is_none_or(|program| program.id != expected);
    // A source that released the action may start another stream, such as
    // the escape pose of held escape buttons. The action keeps its visuals,
    // such as a death fade, and its completion waits for them.
    let released = program.is_some() && world.get::<SourceReleased>(scope).is_some();
    if owns_command && (!replaced || released) {
        return;
    }
    let mut leases = world.query::<(&ReactionLease, &ChildOf)>();
    let mut invocations: Vec<ProgramId> = leases
        .iter(world)
        .filter_map(|(lease, parent)| (parent.parent() == scope).then_some(lease.program))
        .collect();
    let mut children = world.query::<(&ChildLease, &ChildOf)>();
    invocations.extend(
        children
            .iter(world)
            .filter_map(|(lease, parent)| (parent.parent() == scope).then_some(lease.program)),
    );
    if expected != source {
        invocations.push(expected);
    }
    invocations.push(source);
    for invocation in invocations {
        if world
            .get::<ActorProgram>(invocation.actor)
            .is_none_or(|program| program.id != invocation)
        {
            continue;
        }
        if let Some(home) = world.get::<ActorHome>(invocation.actor) {
            let position = home.position;
            let facing = home.facing;
            if let Some(mut pose) = world.get_mut::<TransformSamples>(invocation.actor) {
                pose.current.translation = position;
                pose.current.rotation = facing;
            }
        }
        if let Some(idle) = world.get::<IdlePose>(invocation.actor) {
            let selector = idle.selector;
            if let Err(failure) = program::start(world, invocation.actor, selector) {
                world
                    .entity_mut(invocation.actor)
                    .insert(ProgramState::Fault {
                        description: format!("cancelled actor idle failed: {failure:#}"),
                    });
            }
        }
    }
    let mut participants = world.query::<(Entity, &PlaybackActor)>();
    let actors: Vec<_> = participants
        .iter(world)
        .filter_map(|(entity, binding)| (binding.scope == scope).then_some(entity))
        .collect();
    for entity in actors {
        world.entity_mut(entity).remove::<PlaybackActor>();
    }
    let mut displays = world.query::<(&LiveVitals, &StatusState, &mut DisplayedActor)>();
    for (vitals, statuses, mut display) in displays.iter_mut(world) {
        display.snapshot = settle::live_snapshot(vitals, statuses);
    }
    let mut appearances = world.query::<(&ActorIdentity, &mut ActorDisplay)>();
    for (identity, mut display) in appearances.iter_mut(world) {
        // A resolved death or removal survives scope cancellation, including an
        // unrevealed result: the recipient has left the battle.
        if disappeared.contains(&identity.id) || removed.contains(&identity.id) {
            display.eligible = false;
        }
    }
    if owns_command {
        if let Some(mut active) = world.get_mut::<ActiveCommand>(root) {
            active.current = None;
        }
    }
    if world
        .get::<PlaybackFault>(root)
        .is_some_and(|fault| fault.action == action)
    {
        world.entity_mut(root).remove::<PlaybackFault>();
    }
    if let Some(mut reactions) = world.get_mut::<ReactionQueue>(root) {
        reactions
            .pending
            .retain(|reaction| reaction.action != action);
        // Held requests of earlier passes lapse with the command they belong to.
        if owns_command {
            reactions.held.clear();
        }
    }
    world.entity_mut(root).remove::<ActivePlayback>();
    world.despawn(scope);
}
