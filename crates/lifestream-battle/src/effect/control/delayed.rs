//! Starts action effects after invocation-owned fixed delays.
//!
//! Actor execution creates workers under the action scope. Their clocks advance
//! after fixed actor publication and hold during visual pause. Replaced invocations
//! retire their workers before startup; failures retain the action diagnostic.

use super::EffectControl;
use crate::{
    actor::program::{ActorProgram, ProgramId, ProgramState},
    presentation::action::{ActionPlayback, PlaybackFault},
    turn::clock::TimerHolds,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorControl;

/// Retains effect startup until its delay expires.
#[derive(Component)]
pub(crate) struct DelayedEffectStart {
    /// Scheduling actor invocation that cancels this worker on replacement.
    pub owner: ProgramId,
    /// Remaining battle frames before startup; zero starts on this update.
    pub remaining: u8,
}

/// Creates a delayed startup and acquires its scope's continuation hold.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    delay: u8,
    control: &mut EffectControl,
) -> Result<()> {
    control.pending_delays = control
        .pending_delays
        .checked_add(1)
        .context("delayed effect start count exhausted")?;
    commands.spawn((
        DelayedEffectStart {
            owner: *owner,
            remaining: delay,
        },
        ChildOf(scope),
    ));
    Ok(())
}

/// Advances delayed starts after actor publication in [`FixedUpdate`].
///
/// The scheduling update counts as age zero. Replaced invocations release their
/// holds. Pending action cancellation holds this worker until scope teardown
/// removes its children. Startup failures request logged action cancellation.
pub(crate) fn advance(
    mut commands: Commands,
    mut workers: Query<(Entity, &mut DelayedEffectStart, &ChildOf)>,
    actors: Query<(&ActorProgram, &ProgramState)>,
    mut scopes: Query<(&mut EffectControl, &ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
    holds: Query<&TimerHolds>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok((mut control, playback, root)) = scopes.get_mut(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        let actor = actors.get(worker.owner.actor);
        if actor
            .as_ref()
            .map_or(true, |(program, _)| program.id != worker.owner)
        {
            control.pending_delays = control.pending_delays.saturating_sub(1);
            commands.entity(entity).despawn();
            continue;
        }
        if actor.is_ok_and(|(_, state)| matches!(state, ProgramState::Fault { .. }))
            || faults.contains(root.parent())
            || holds.get(root.parent()).is_ok_and(|holds| holds.paused)
        {
            continue;
        }
        if worker.remaining != 0 {
            worker.remaining -= 1;
            continue;
        }
        match control.apply(&ActorControl::StartEffect) {
            Ok(true) => {
                control.pending_delays = control.pending_delays.saturating_sub(1);
                commands.entity(entity).despawn();
            }
            Ok(false) => {}
            Err(error) => {
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: playback.resolved.id,
                    description: format!("{error:#}"),
                });
            }
        }
    }
}
