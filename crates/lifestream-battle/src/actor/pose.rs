//! Retains actor idle and hurt selectors across presentation boundaries.
//!
//! Actor construction selects the default pose. The party pose selection
//! changes the request synchronously. Enemy scripts write [`ScriptIdle`], which
//! [`show_script_idle`] and action playback copy to the shown [`IdlePose`] at
//! fixed points. Action playback uses the retained selector when returning the
//! model to idle. [`switch`] restarts the stream of a ready actor whose idle
//! selector changed.

use super::program::{self, ActorProgram, AnimationBinding, ProgramState, ReleaseLevel};
use crate::presentation::action::PlaybackActor;

use bevy::prelude::*;
use log::error;

/// Retains the actor's requested idle presentation until another request replaces it.
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct IdlePose {
    /// Actor-owned idle selector in model action-table units; zero selects the default pose.
    pub selector: u8,
}

/// Retains an enemy's script-owned idle selector, AI field `0x10`.
///
/// Enemy scripts read and write this value; the model shows [`IdlePose`]. The
/// value reaches [`IdlePose`] after the setup scripts, when the enemy's own
/// action playback starts and when an action retires with no further pending
/// action. A counter that changes the idle selector therefore lets the hit that
/// triggered it play with the old idle stream: field `0x10` of the Midgar Zolom
/// (scene enemy 81) changes to 5 in its counter, and its idle changes once the
/// player's attack has played, before its "Change" action runs.
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct ScriptIdle {
    /// Script-requested idle selector in model action-table units.
    pub selector: u8,
}

/// Retains the actor's default hurt response until another request replaces it.
#[derive(Component, Clone, Copy)]
pub(crate) struct HurtAction {
    /// Actor-owned action-stream selector; construction supplies 0x05 for party actors and 0x01 for enemies.
    pub selector: u8,
}

/// Shows changed idle selectors on battle frames in [`FixedUpdate`], after the party pose selection.
///
/// An actor is ready when no playback scope binds it and it has no program, or
/// its program returned to idle, holds its last instruction or ended its stream
/// at an effect wait. A ready actor whose current stream differs from
/// [`IdlePose::selector`] restarts at the first instruction of the selected
/// stream on this battle frame and stays ready, so pressing or releasing the
/// escape buttons, low HP or Death changes the pose without waiting for the
/// current idle cycle. Actors in an action or reaction keep their stream until
/// it returns to idle; that return reads the new selector. An actor that a
/// playing action still binds, such as a caster whose spell effect still plays,
/// keeps its program until the action retires: the action's completion and
/// cancellation follow that program. Faulted programs stay with their recovery
/// owner.
pub(crate) fn switch(world: &mut World) {
    let mut actors = world.query_filtered::<(
        Entity,
        &IdlePose,
        Option<&ActorProgram>,
        Option<&ProgramState>,
        Has<PlaybackActor>,
    ), With<AnimationBinding>>();
    let changed: Vec<(Entity, u8)> = actors
        .iter(world)
        .filter(|(_, idle, program, state, bound)| {
            // A restart replaces the program, which the binding action reads as
            // a cancelled or failed source; bound actors wait until it retires.
            let ended = matches!(state, Some(ProgramState::Ended));
            let ready = !bound
                && program
                    .is_none_or(|program| program.release == ReleaseLevel::Completed || ended)
                && !matches!(state, Some(ProgramState::Fault { .. }));
            // Actors without a program show the startup idle stream 0.
            let current = program.map_or(0, |program| program.cursor.stream);
            ready && current != idle.selector
        })
        .map(|(entity, idle, ..)| (entity, idle.selector))
        .collect();
    for (actor, stream) in changed {
        if let Err(failure) = program::start(world, actor, stream) {
            error!("Battle idle stream {stream:#x} failed: {failure:#}");
            continue;
        }
        // The restart keeps the actor ready, so a later selector change
        // restarts the stream again without waiting for its return to idle.
        if let Some(mut program) = world.get_mut::<ActorProgram>(actor) {
            program.release = ReleaseLevel::Completed;
        }
    }
}

/// Shows the script-owned idle selector of every enemy.
///
/// Runs after enemy setup scripts; [`switch`] then restarts ready actors on the
/// new stream.
pub(crate) fn show_script_idle(world: &mut World) {
    let mut enemies = world.query::<(&ScriptIdle, &mut IdlePose)>();
    for (script, mut pose) in enemies.iter_mut(world) {
        if pose.selector != script.selector {
            pose.selector = script.selector;
        }
    }
}
