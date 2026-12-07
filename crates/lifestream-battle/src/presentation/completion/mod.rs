//! Retains source release boundaries and retires recipient and child invocation leases.
//!
//! Fixed actor execution emits transient invocation releases. Playback latches
//! matching source releases until scope retirement. Result delivery, camera
//! ownership and required visual work supply their completion boundaries separately.

use super::{
    action::{ActionPlayback, PlaybackBindings},
    reveal::ReactionLease,
};
use crate::actor::program::{self, ActorProgram, ActorReleased, ProgramId, ReleaseLevel};

use bevy::prelude::*;
use log::error;

mod cancel;
mod fault;
mod retire;

pub(crate) use cancel::cancel;
pub(crate) use fault::abort;
pub(crate) use retire::{advance, collect, PlaybackFinished};

/// Marks the source invocation's release throughout its action scope.
///
/// The release bridge inserts it after actor execution. Result delivery also
/// inserts it when a terminal source reaction replaces that invocation. Playback retirement
/// consumes it alongside result delivery and required visual completion.
#[derive(Component)]
pub(crate) struct SourceReleased;

/// Retains a terminal reaction that replaces the source invocation.
///
/// Result delivery stores the replacement when the source reacts to its own
/// terminal hit. Completion and cancellation compare this identity until the
/// action retires, so an unrelated replacement cannot release its command.
#[derive(Component)]
pub(crate) struct SourceReaction {
    /// Result-produced replacement identity authoritative throughout the action scope.
    pub program: ProgramId,
}

/// Keeps a child actor invocation's action bindings authoritative until release or replacement.
///
/// Actor execution creates this scope child when it starts another actor's stream.
/// Completion waits for its removal; cancellation retires its matching invocation.
#[derive(Component)]
pub(crate) struct ChildLease {
    /// Actor-owned invocation identity latched when the child stream starts.
    pub program: ProgramId,
}

/// Latches matching source releases after actor execution in [`FixedUpdate`].
///
/// Releases from replaced invocations or departed scopes cannot change another
/// action's completion. Repeated events retain the existing release marker.
pub(crate) fn latch_release(
    mut commands: Commands,
    mut releases: MessageReader<ActorReleased>,
    scopes: Query<(Entity, &ActionPlayback), Without<SourceReleased>>,
) {
    for release in releases.read() {
        for (scope, playback) in &scopes {
            if playback.source == release.program {
                commands.entity(scope).insert(SourceReleased);
            }
        }
    }
}

/// Marks the [`ChildLease`] of a closing stream, so the next closing stream waits for it.
#[derive(Component)]
pub(crate) struct ClosingLease;

/// Starts a released action's next closing stream in [`FixedUpdate`] after [`latch_release`].
///
/// Each closing stream runs under a [`ChildLease`], so playback retires only after
/// it releases; the next one starts once the previous lease retires. A failed
/// start logs and moves on to the next stream.
pub(crate) fn play_closing(world: &mut World) {
    let running: Vec<Entity> = world
        .query_filtered::<&ChildOf, With<ClosingLease>>()
        .iter(world)
        .map(|parent| parent.parent())
        .collect();
    let pending: Vec<(Entity, Entity)> = world
        .query_filtered::<(Entity, &ActionPlayback, &PlaybackBindings), With<SourceReleased>>()
        .iter(world)
        .filter(|(scope, playback, _)| {
            !playback.plan.closing.is_empty() && !running.contains(scope)
        })
        .map(|(scope, _, bindings)| (scope, bindings.acting))
        .collect();
    for (scope, acting) in pending {
        let Some(stream) = world
            .get_mut::<ActionPlayback>(scope)
            .and_then(|mut playback| playback.plan.closing.pop_front())
        else {
            continue;
        };
        match program::start(world, acting, stream) {
            Ok(program) => {
                // The closing stream replaces the source invocation on the acting
                // actor, so it becomes the source that completion and cancellation
                // check.
                if let Some(mut playback) = world.get_mut::<ActionPlayback>(scope) {
                    playback.source = program;
                }
                world.spawn((ChildLease { program }, ClosingLease, ChildOf(scope)));
            }
            Err(error) => error!("Battle closing stream {stream:#x} failed: {error:#}"),
        }
    }
}

/// Retires released or replaced recipient and child leases after actor execution in [`FixedUpdate`].
///
/// Failed invocations publish release during recovery so their leases retire.
/// Replacement retires the earlier response while its successor owns actor playback.
pub(crate) fn release_reactions(
    mut commands: Commands,
    leases: Query<
        (Entity, Option<&ReactionLease>, Option<&ChildLease>),
        Or<(With<ReactionLease>, With<ChildLease>)>,
    >,
    actors: Query<&ActorProgram>,
) {
    for (entity, reaction, child) in &leases {
        let Some(expected) = reaction
            .map(|lease| &lease.program)
            .or_else(|| child.map(|lease| &lease.program))
        else {
            continue;
        };
        let finished = actors.get(expected.actor).map_or(true, |program| {
            program.id != *expected || program.release != ReleaseLevel::Bound
        });
        if finished {
            commands.entity(entity).despawn();
        }
    }
}
