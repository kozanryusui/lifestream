//! Cancels failed actor invocations and forwards required playback failures.
//!
//! Fixed execution produces fault state. Recovery logs it, holds the motion and
//! releases the invocation before completion consumes actor releases. A bound
//! action receives a cancellation request; unbound actors retain their last pose.

use super::{ActorProgram, ActorReleased, AnimationBinding, ProgramState, ReleaseLevel};
use crate::{
    actor::motion::{MotionClock, MotionPlayback},
    presentation::action::{ActionPlayback, PlaybackActor, PlaybackFault},
};

use bevy::prelude::*;
use log::error;

/// Aborts faulted actor programs after execution and before release consumers in [`FixedUpdate`].
///
/// Recovery runs during pause as well. It logs each failure before replacing the
/// fault state with a held pose, publishes any outstanding release and requests
/// cancellation of the actor's bound action. Later stream selection can replace it.
pub(crate) fn abort(
    mut commands: Commands,
    mut releases: MessageWriter<ActorReleased>,
    mut actors: Query<(
        &mut ActorProgram,
        &mut ProgramState,
        &AnimationBinding,
        Option<&PlaybackActor>,
    )>,
    mut players: Query<&mut MotionPlayback>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
) {
    for (mut program, mut state, binding, participant) in &mut actors {
        let ProgramState::Fault { description } = &*state else {
            continue;
        };
        error!("Battle actor animation aborted: {description}");
        if let Some((playback, parent)) =
            participant.and_then(|participant| scopes.get(participant.scope).ok())
        {
            if !faults.contains(parent.parent()) {
                commands.entity(parent.parent()).insert(PlaybackFault {
                    action: playback.resolved.id,
                    description: description.clone(),
                });
            }
        }
        if let Ok(mut player) = players.get_mut(binding.player) {
            player.clock = MotionClock::Held;
        }
        *state = ProgramState::Held;
        if program.release == ReleaseLevel::Bound {
            program.release = ReleaseLevel::Released;
            releases.write(ActorReleased {
                program: program.id,
            });
        }
    }
}
