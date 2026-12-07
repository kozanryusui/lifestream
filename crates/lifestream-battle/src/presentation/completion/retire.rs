//! Releases completed commands while retaining their cosmetic presentation scopes.
//!
//! Completion reads source release, result delivery and required actor/resource
//! workers after the fixed presentation pass. Audio, number and sprite tails retain
//! action ownership until their final child retires.

use super::{ChildLease, SourceReaction, SourceReleased};
use crate::{
    action::{
        reaction::ReactionQueue,
        result::{ResolvedActions, VisualGroupKind},
    },
    actor::{
        pose::{IdlePose, ScriptIdle},
        program::{ActorProgram, ProgramState, ReleaseLevel},
        tracks::PlacementTrack,
    },
    ai::runtime::{AiFault, AiRuntime},
    combatant::{
        limit::LimitGauge,
        state::{ActorFlags, AiActor},
        ActorIdentity,
    },
    effect::control::EffectControl,
    presentation::{
        action::{ActionPlayback, ActivePlayback, PlaybackActor, PlaybackFault},
        appearance::{DisappearanceFade, DisappearanceRequest},
        cue::{CueSchedule, ResultDelivery},
        resources::ResourceCommit,
        reveal::ReactionLease,
    },
    status::transitions::{self, PendingDeath},
    turn::{
        atb::AtbState,
        clock::TimerHolds,
        command::{ActiveCommand, BattleCommand, CommandPhase},
    },
};

use bevy::prelude::*;

/// Retains a completed action scope until its cosmetic children retire.
///
/// [`advance`] inserts this marker after releasing command and actor bindings.
/// [`collect`] despawns the scope when it has no children. Action results remain
/// available to cosmetic workers throughout that interval.
#[derive(Component)]
pub(crate) struct PlaybackFinished;

/// Releases required work after the fixed presentation pass in [`FixedUpdate`].
///
/// The source must release, every result must be delivered, every closing
/// stream must have started, and cue schedules, resource commits, recipient and
/// child leases, recipient disappearances and source placement tracks must
/// finish. A dying actor therefore finishes fading before the
/// battle can end.
/// Effect continuation and the camera's continuation and instruction gate must permit release.
/// Scene pause and faults hold completion. Cosmetic children continue independently.
/// Scenes without AI execution discard their pending reaction requests at this boundary.
/// A completed source with no remaining workers cancels undelivered primary results.
/// A command that [`QueuedCommand::continues`] returns to [`CommandPhase::Selected`]
/// for its next pass instead of releasing command ownership. A 2x-Cut or 4x-Cut
/// pass that resolved with the first one moves the command to that stored pass
/// in [`CommandPhase::Resolved`], so it plays without preparing again.
/// Formation dispatch runs after deferred completion markers publish and before
/// collection, so scripts observe released command ownership within this tick.
/// Release copies each party Limit amount into its gauge's timer target and
/// applies pending Death entries, so a killed enemy leaves targeting when the
/// killing action's playback completes; while a stored pass follows, they wait
/// for it.
/// When no further resolved action is pending, every enemy's script idle
/// selector becomes its shown idle selector.
/// Classes 5 and 6 consume ATB readiness. Lower classes consume it only for an actor
/// with a held gauge and no further queued work, which ends an AI turn after its actions.
pub(crate) fn advance(
    mut commands: Commands,
    mut roots: Query<
        (
            Entity,
            &ActivePlayback,
            &mut ActiveCommand,
            Option<Mut<TimerHolds>>,
            Has<AiRuntime>,
            Option<&mut ReactionQueue>,
            Option<&ResolvedActions>,
        ),
        (Without<PlaybackFault>, Without<AiFault>),
    >,
    scopes: Query<
        (
            &ActionPlayback,
            &ResultDelivery,
            &EffectControl,
            Option<&SourceReaction>,
        ),
        With<SourceReleased>,
    >,
    programs: Query<(&ActorProgram, Option<&ProgramState>)>,
    required: Query<
        &ChildOf,
        Or<(
            With<CueSchedule>,
            With<ResourceCommit>,
            With<ReactionLease>,
            With<ChildLease>,
            With<DisappearanceRequest>,
            With<DisappearanceFade>,
        )>,
    >,
    tracks: Query<&PlacementTrack>,
    participants: Query<(Entity, &PlaybackActor)>,
    mut gauges: Query<(&ActorIdentity, &mut AtbState)>,
    mut limits: Query<&mut LimitGauge>,
    mut dying: Query<(Entity, &mut ActorFlags, &AiActor), With<PendingDeath>>,
    mut idles: Query<(&ScriptIdle, &mut IdlePose)>,
) {
    let Ok((root, active, mut command, mut holds, has_ai, reactions, resolved)) =
        roots.single_mut()
    else {
        return;
    };
    if holds.as_ref().is_some_and(|holds| holds.paused) {
        return;
    }
    let scope = active.scope;
    let Ok((playback, delivery, effects, reaction)) = scopes.get(scope) else {
        return;
    };
    let Some(execution) = command.current.as_ref() else {
        return;
    };
    if !matches!(&execution.phase, CommandPhase::Resolved(id) if *id == playback.resolved.id)
        || execution.queued.actor != playback.resolved.actor
        || !effects.permits_continuation()
        || !delivery.pending.is_empty()
    {
        return;
    }
    let Ok(result) = &playback.resolved.outcome else {
        return;
    };
    let source = &playback.source;
    let expected = reaction.map_or(source, |reaction| &reaction.program);
    let Ok((program, state)) = programs.get(expected.actor) else {
        commands.entity(root).insert(PlaybackFault {
            action: playback.resolved.id,
            description: "completion source invocation is absent".to_owned(),
        });
        return;
    };
    // The source already released the action, so a later pose change, such as
    // the escape pose that a held escape input starts, may replace its
    // invocation; the action then waits for its visuals, such as a death fade.
    let replaced = program.id != *expected;
    if !replaced
        && (program.release == ReleaseLevel::Bound
            || state.is_some_and(|state| matches!(state, ProgramState::Fault { .. })))
    {
        return;
    }
    // A closing stream that has not started yet, such as the step back after
    // a failed reach, belongs to the action too: the action waits until
    // every closing stream started and released.
    if !playback.plan.closing.is_empty()
        || required.iter().any(|parent| parent.parent() == scope)
        || tracks.iter().any(|track| track.owner == *source)
    {
        return;
    }
    // An action whose stream requests no effect and schedules no cue has nothing to
    // reveal its primary results; they keep their resolved values without a display.
    // Later groups do not need a cue, so they always wait for their delivery.
    let revealable = effects.requested
        || delivery.next_schedule != 0
        || result
            .groups
            .iter()
            .any(|group| !matches!(group.kind, VisualGroupKind::Primary));
    if revealable
        && result.groups.iter().any(|group| {
            group
                .hits
                .iter()
                .any(|hit| !delivery.delivered.contains(&hit.id))
        })
    {
        if program.release == ReleaseLevel::Completed
            && result.groups.iter().any(|group| {
                matches!(group.kind, VisualGroupKind::Primary)
                    && group
                        .hits
                        .iter()
                        .any(|hit| !delivery.delivered.contains(&hit.id))
            })
        {
            commands.entity(root).insert(PlaybackFault {
                action: playback.resolved.id,
                description: "actor animation completed with undelivered primary results"
                    .to_owned(),
            });
        }
        return;
    }
    if !has_ai {
        // Inspection can omit AI execution; retirement closes those unused reaction contexts.
        if let Some(mut reactions) = reactions {
            reactions
                .pending
                .retain(|reaction| reaction.action != playback.resolved.id);
            reactions
                .held
                .retain(|reaction| reaction.action != playback.resolved.id);
        }
    }
    for (entity, binding) in &participants {
        if binding.scope == scope {
            commands.entity(entity).remove::<PlaybackActor>();
        }
    }
    // The last played action shows every enemy's script idle request, such as
    // the one a counter wrote during this action.
    if resolved.is_none_or(|resolved| resolved.pending.is_empty()) {
        for (script, mut pose) in &mut idles {
            if pose.selector != script.selector {
                pose.selector = script.selector;
            }
        }
    }
    let next = execution.queued.command.next_pass(result);
    let quadra = execution.queued.quadra.filter(|remaining| *remaining > 0);
    // Later 2x-Cut and 4x-Cut passes resolved with the first one and wait in
    // the outbox; a pass that stopped early leaves none.
    let slash = matches!(next, Some(BattleCommand::Slash { .. }));
    let stored = resolved
        .and_then(|resolved| resolved.pending.front())
        .filter(|front| slash && front.actor == execution.queued.actor)
        .map(|front| front.id);
    if let (Some(next), Some(id)) = (next.clone(), stored) {
        // The stored pass plays next under the same command ownership.
        if let Some(execution) = command.current.as_mut() {
            execution.queued.command = next;
            execution.phase = CommandPhase::Resolved(id);
        }
    } else if let Some(next) = next.filter(|_| !slash) {
        // The next pass prepares and resolves again under the same command ownership.
        if let Some(execution) = command.current.as_mut() {
            execution.queued.command = next;
            execution.phase = CommandPhase::Selected;
        }
    } else if let Some(remaining) = quadra {
        // The next Quadra Magic cast prepares again without costs.
        if let Some(execution) = command.current.as_mut() {
            execution.queued.quadra = Some(remaining - 1);
            execution.phase = CommandPhase::Selected;
        }
    } else {
        // The selector ends the turn once the work that follows this action is done.
        command.current = None;
        // The effect lock ends with the action that set it.
        if let Some(holds) = holds.as_mut() {
            holds.effect = false;
        }
    }
    // A finished action publishes the party's Limit amounts as the displayed gauges' target
    // and empties the displayed gauge its Limit command spent.
    for mut limit in &mut limits {
        limit.publish_target();
        if limit.spent {
            limit.displayed = 0;
            limit.spent = false;
        }
    }
    // Death entries of this action take effect now, before the end-of-battle
    // check. They wait for the last stored pass, which can still strike the dead.
    for (actor, mut flags, ai) in dying.iter_mut().filter(|_| stored.is_none()) {
        transitions::settle_death(
            &mut commands,
            actor,
            &mut flags,
            &ai.slot,
            gauges
                .get_mut(actor)
                .ok()
                .map(|(_, gauge)| gauge)
                .as_deref_mut(),
            limits.get_mut(actor).ok().as_deref_mut(),
        );
    }
    commands.entity(root).remove::<ActivePlayback>();
    commands.entity(scope).insert(PlaybackFinished);
}

/// Retires completed scopes after cosmetic workers advance in [`FixedUpdate`].
///
/// Remaining children retain the action's results and asset access. Scope retirement
/// occurs only after their own lifetimes finish, preserving concurrent visual tails.
pub(crate) fn collect(
    mut commands: Commands,
    scopes: Query<(Entity, Option<&Children>), With<PlaybackFinished>>,
) {
    for (scope, children) in &scopes {
        if children.is_none_or(|children| children.is_empty()) {
            commands.entity(scope).despawn();
        }
    }
}
