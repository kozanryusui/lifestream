//! Owns the Recommended and Wait command-prompt timer boundary.
//!
//! Ordinary playback starts prompt tracking. New readiness activates its timeout;
//! each 60 Hz timer step advances it before timer holds are checked. Logical
//! command completion clears tracking. Scene teardown drops the component.

use super::{
    clock::{TimerHolds, TimerPolicy},
    command::{ActiveCommand, CommandPhase, PendingCommands, SchedulingClass},
};

use bevy::prelude::*;
use lifestream_state::AtbMode;

/// Retains action-owned prompt progress until logical completion or scene teardown.
#[derive(Component, Debug, Default)]
pub(crate) enum CommandPrompt {
    /// Permits timer progress without an active ordinary playback prompt.
    #[default]
    Inactive,
    /// Waits for a readiness threshold before counting timeout units.
    WaitingForReadiness,
    /// Counts toward the strict `0x4000` timer-hold threshold.
    Timing {
        /// Timer-owned accumulated base units, saturating at the 32-bit maximum.
        elapsed: u32,
    },
}

impl CommandPrompt {
    /// Activates timeout tracking when an actor first becomes ready during the action.
    pub(super) fn observe_readiness(&mut self) {
        if matches!(self, Self::WaitingForReadiness) {
            *self = Self::Timing { elapsed: 0 };
        }
    }

    /// Advances a 60 Hz prompt step and reports whether timeout holds timers.
    ///
    /// The caller skips explicit pause. Submenu and phase holds still permit
    /// timeout accumulation. The strict threshold uses raw `0x4000` base units.
    pub(super) fn advance(&mut self, base: u32) -> bool {
        if let Self::Timing { elapsed } = self {
            *elapsed = elapsed.saturating_add(base);
            *elapsed > 0x4000
        } else {
            false
        }
    }
}

/// Starts prompt tracking after ordinary playback selection in [`FixedUpdate`].
///
/// Recommended and Wait start timeout immediately when another ordinary command
/// is queued; otherwise readiness activates it. Active mode permits timer progress.
pub(crate) fn begin(world: &mut World, root: Entity) {
    let enabled = world
        .get::<TimerPolicy>(root)
        .is_some_and(|policy| !matches!(policy.mode, AtbMode::Active));
    let ordinary = world
        .get::<ActiveCommand>(root)
        .and_then(|active| active.current.as_ref())
        .is_some_and(|execution| execution.queued.class == SchedulingClass::ORDINARY);
    if !enabled || !ordinary {
        return;
    }
    let pending = world
        .get::<PendingCommands>(root)
        .and_then(|pending| pending.lanes.get(6))
        .is_some_and(|lane| !lane.is_empty());
    if let Some(mut prompt) = world.get_mut::<CommandPrompt>(root) {
        *prompt = if pending {
            CommandPrompt::Timing { elapsed: 0 }
        } else {
            CommandPrompt::WaitingForReadiness
        };
    }
}

/// Clears completed or cancelled prompt ownership in [`FixedUpdate`] before ATB.
///
/// Resolved command ownership retains its prompt through required playback work.
/// Cosmetic tails continue after the prompt clears.
pub(crate) fn reset_finished(
    mut roots: Query<(&ActiveCommand, &mut CommandPrompt, &mut TimerHolds)>,
) {
    for (active, mut prompt, mut holds) in &mut roots {
        if !active
            .current
            .as_ref()
            .is_some_and(|execution| matches!(execution.phase, CommandPhase::Resolved(_)))
        {
            *prompt = CommandPrompt::Inactive;
            holds.prompt = false;
        }
    }
}
