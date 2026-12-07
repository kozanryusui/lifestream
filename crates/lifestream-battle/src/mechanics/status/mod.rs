//! Advances combat status durations using the accepted scene's timer steps.
//!
//! Turn advancement supplies eligible 60 Hz steps within each 15 Hz logic tick.
//! Actors own duration counters and fractional progress; the scene owns the base
//! clock. Expiry changes combat statuses and queues changes for presentation.
//! Periodic HP owns idle-boundary resource changes. Poison expiry queues self-target
//! damage; Death Sentence expiry queues its kernel attack.
//! Forced party control supplies weapon commands to turn selection.

use crate::{
    action::target::TargetingPolicy,
    combatant::{
        state::AiActor,
        status::{StatusSet, StatusState},
        support::EnemySkills,
        ActorIdentity,
    },
    turn::{
        clock::{TimerHolds, TimerPolicy, TimerSteps},
        command::{
            ActiveCommand, BattleCommand, PendingCommands, QueuedCommand, QueuedWork,
            SchedulingClass, PENDING_CAPACITY,
        },
    },
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use log::error;
use std::collections::VecDeque;

pub(crate) mod control;
pub(crate) mod periodic;
pub(crate) mod transitions;

/// Selects an actor's status rate in multiples of the scene base increment.
///
/// [`StatusEffect::Death`], [`StatusEffect::Stop`] and captivity modes 0 or 3 halt it.
/// Captivity mode 1 keeps the status clock running while ATB is held.
/// [`StatusEffect::Slow`] precedes [`StatusEffect::Haste`] when both are set.
pub(super) fn actor_rate(statuses: &StatusSet, targeting: &TargetingPolicy) -> u32 {
    if statuses.contains(&StatusEffect::Death)
        || statuses.contains(&StatusEffect::Stop)
        || (statuses.contains(&StatusEffect::Imprisoned)
            && matches!(targeting.captivity_mode, 0 | 3))
    {
        0
    } else if statuses.contains(&StatusEffect::Slow) {
        1
    } else if statuses.contains(&StatusEffect::Haste) {
        4
    } else {
        2
    }
}

/// Selects the clock decaying a status duration.
enum DecayClock {
    /// Uses the scene's base clock even while an actor is stopped or dead.
    Base,
    /// Uses the actor's status clock with Haste, Slow, Stop and Death rates.
    Actor,
    /// Uses the actor's secondary clock independently of battle speed.
    Secondary,
}

/// Defines a timed status and its entry counter.
struct DurationSpec {
    /// Combat status whose entry initializes this duration.
    effect: StatusEffect,
    /// Native countdown units initialized on status entry.
    initial: u8,
    /// Clock supplying whole countdown units during eligible timer steps.
    clock: DecayClock,
}

/// Duration definitions initialized from native status duration bytes.
const DURATIONS: [DurationSpec; 12] = [
    DurationSpec {
        effect: StatusEffect::Stop,
        initial: 30,
        clock: DecayClock::Base,
    },
    DurationSpec {
        effect: StatusEffect::Paralysis,
        initial: 20,
        clock: DecayClock::Base,
    },
    DurationSpec {
        effect: StatusEffect::Barrier,
        initial: 127,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::MagicBarrier,
        initial: 127,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::Sleep,
        initial: 100,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::Regenerate,
        initial: 127,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::DualDrain,
        initial: 127,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::Shield,
        initial: 64,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::Peerless,
        initial: 64,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::Numb,
        initial: 30,
        clock: DecayClock::Secondary,
    },
    DurationSpec {
        effect: StatusEffect::Poison,
        initial: 10,
        clock: DecayClock::Actor,
    },
    DurationSpec {
        effect: StatusEffect::DeathSentence,
        initial: 60,
        clock: DecayClock::Secondary,
    },
];

/// Retains actor duration counters and fractional status-clock progress until teardown.
#[derive(Component, Default, Debug)]
pub(crate) struct StatusTimers {
    /// Timer-owned native countdown units, indexed by the duration definitions.
    ///
    /// Counters change only at action boundaries, so they hold the units
    /// committed at the last boundary.
    pub(crate) remaining: [u8; 12],
    /// Statuses whose counters were set up at the last boundary.
    timed: StatusSet,
    /// Timer-owned fractional units of the actor clock; the native countdown
    /// threshold is `0x2000`. Units above it are pending until the next boundary.
    fraction: u32,
    /// Actor-clock units below `0x2000` kept by the last boundary commit.
    carry: u32,
    /// Timer-owned fractional units of the secondary clock; the native countdown
    /// threshold is `0x1000`. Units above it are pending until the next boundary.
    secondary_fraction: u32,
    /// Secondary-clock units below `0x1000` kept by the last boundary commit.
    secondary_carry: u32,
}

impl StatusTimers {
    /// Returns the countdown units the display shows for a timed `effect`.
    ///
    /// Actor- and secondary-clock countdowns subtract the whole units that
    /// elapsed since the last boundary commit, without the carry that commit
    /// kept, so the shown value keeps falling during an action while the
    /// counter waits for the next boundary. It can therefore show one unit more
    /// than the next committed value. Base-clock countdowns show the committed
    /// units. Untimed and inactive statuses return zero.
    pub(crate) fn shown_for(&self, effect: &StatusEffect) -> u8 {
        DURATIONS
            .iter()
            .zip(&self.remaining)
            .find(|(spec, _)| spec.effect == *effect)
            .map_or(0, |(spec, remaining)| {
                let pending = match spec.clock {
                    DecayClock::Secondary => {
                        self.secondary_fraction.saturating_sub(self.secondary_carry) >> 12
                    }
                    DecayClock::Actor => self.fraction.saturating_sub(self.carry) >> 13,
                    DecayClock::Base => 0,
                };
                remaining.saturating_sub(pending.min(255) as u8)
            })
    }
}

/// Retains scene base-clock fractional progress until battle teardown.
#[derive(Component, Default)]
pub(crate) struct StatusClock {
    /// Timer-owned fractional units of the base clock; the native countdown
    /// threshold is `0x2000`. Units above it are pending until the next boundary.
    fraction: u32,
}

/// Advances duration counters after ATB and before command selection in [`FixedUpdate`].
///
/// Clocks accumulate every eligible step, but counters change only while no
/// command is active, like the original's post-action commit:
///
/// 1. Elapsed whole units count down the counters set up earlier. Expiry clears
///    the status; Numb expiry replaces it
///    with Petrify. Poison expiry resets its counter and queues class-3
///    self-target damage. Death Sentence expiry queues its class-3 kernel
///    attack and clears during preparation.
/// 2. Counters of statuses that entered or left [`StatusState::settled`] since
///    the last boundary are set up or cleared.
///
/// An action's inflicted statuses therefore start their countdown when the
/// action ends. An exhausted command capacity logs and skips that occurrence.
/// The preceding status snapshot advances after this pass. Explicit pause
/// preserves transitions and fractional clocks. Other timer holds preserve
/// clock progress while permitting status entry and exit.
pub(crate) fn advance(
    mut roots: Query<(
        &TimerPolicy,
        &TimerHolds,
        &TimerSteps,
        &TargetingPolicy,
        &ActiveCommand,
        &mut StatusClock,
        &mut PendingCommands,
    )>,
    mut actors: Query<(
        &ActorIdentity,
        &AiActor,
        &mut StatusState,
        &mut StatusTimers,
    )>,
) {
    let Ok((policy, holds, steps, targeting, active, mut clock, mut pending)) = roots.single_mut()
    else {
        return;
    };
    if holds.paused {
        return;
    }
    let boundary = active.current.is_none();
    let base = policy.base.saturating_mul(u32::from(steps.count));
    clock.fraction = clock.fraction.saturating_add(base);
    let base_decay = if boundary {
        let decay = clock.fraction >> 13;
        clock.fraction &= 0x1fff;
        decay
    } else {
        0
    };
    let mut ordered: Vec<_> = actors.iter_mut().collect();
    ordered.sort_by_key(|(_, ai, _, _)| usize::from(&ai.slot));
    for (identity, _, mut statuses, mut timers) in ordered {
        // Clocks run at the rate of the statuses settled at the last action boundary.
        let multiplier = actor_rate(&statuses.settled, targeting);
        timers.fraction = timers
            .fraction
            .saturating_add(base.saturating_mul(multiplier));
        // Secondary rates use 0x22, 0x44 or 0x88 per eligible 60 Hz step.
        timers.secondary_fraction = timers
            .secondary_fraction
            .saturating_add(u32::from(steps.count) * 0x22 * multiplier);
        if !boundary {
            statuses.previous = statuses.current;
            continue;
        }
        let actor_decay = timers.fraction >> 13;
        timers.fraction &= 0x1fff;
        timers.carry = timers.fraction;
        let secondary_decay = timers.secondary_fraction >> 12;
        timers.secondary_fraction &= 0xfff;
        timers.secondary_carry = timers.secondary_fraction;
        for (spec, remaining) in DURATIONS.iter().zip(&mut timers.remaining) {
            if !statuses.settled.contains(&spec.effect) {
                *remaining = 0;
                continue;
            }
            if *remaining == 0 {
                continue;
            }
            let decay = match spec.clock {
                DecayClock::Base => base_decay,
                DecayClock::Actor => actor_decay,
                DecayClock::Secondary => secondary_decay,
            };
            *remaining = remaining.saturating_sub(decay.min(255) as u8);
            if *remaining == 0 {
                if matches!(
                    spec.effect,
                    StatusEffect::Poison | StatusEffect::DeathSentence
                ) {
                    let command = if spec.effect == StatusEffect::Poison {
                        *remaining = spec.initial;
                        BattleCommand::PoisonTick
                    } else {
                        BattleCommand::DeathSentence
                    };
                    if pending.lanes.iter().map(VecDeque::len).sum::<usize>()
                        + pending.deferred.len()
                        >= PENDING_CAPACITY
                    {
                        error!("Battle status action {command:?} skipped: pending command capacity is exhausted");
                    } else {
                        pending.lanes[3].push_back(QueuedWork::Command(QueuedCommand {
                            actor: identity.id,
                            command,
                            class: SchedulingClass::STATUS,
                            reservation: None,
                            mimed: false,
                            controller: None,
                            follow: false,
                            quadra: None,
                        }));
                    }
                    continue;
                }
                statuses.current.remove(&spec.effect);
                if spec.effect == StatusEffect::Numb {
                    statuses.current.remove_all(&StatusSet::PETRIFY_CLEARED);
                    statuses.current.insert(&StatusEffect::Petrify);
                }
            }
        }
        // New durations start after the elapsed time is committed, so they
        // begin with their full count.
        let changed = statuses.settled.symmetric_difference(&timers.timed);
        for (spec, remaining) in DURATIONS.iter().zip(&mut timers.remaining) {
            if changed.contains(&spec.effect) {
                *remaining = if statuses.settled.contains(&spec.effect) {
                    spec.initial
                } else {
                    0
                };
            }
        }
        timers.timed = statuses.settled;
        statuses.previous = statuses.current;
    }
}

/// Settles actor statuses at the action boundary in [`FixedUpdate`].
///
/// Runs only at [`action_settled`](crate::mechanics::settle::action_settled)
/// boundaries. While a command is active or its playback runs, the settled set
/// keeps the statuses from before the action, so a Stop, Sleep, Petrify,
/// Paralysis or Imprisoned target keeps its gauge running until the inflicting
/// action ends; the gauge switches rate on the next tick. Enemy Skills learned
/// during the action become listed at the same boundary.
pub(crate) fn settle(mut actors: Query<&mut StatusState>, mut skills: Query<&mut EnemySkills>) {
    for mut statuses in &mut actors {
        if statuses.settled != statuses.current {
            statuses.settled = statuses.current;
        }
    }
    for mut skills in &mut skills {
        if skills.listed != skills.learned {
            skills.listed = skills.learned;
        }
    }
}

/// Applies a hit's status changes to presentation while preserving timer expiries.
///
/// Unchanged statuses keep their displayed state. Timed additions require the status
/// to remain live when the cue arrives; a duration can finish during playback.
pub(crate) fn apply_hit_status(
    displayed: &mut StatusSet,
    before: &StatusSet,
    after: &StatusSet,
    current: &StatusSet,
) {
    let changed = before.symmetric_difference(after);
    let mut added = changed.intersection(after);
    for spec in &DURATIONS {
        if !current.contains(&spec.effect) {
            added.remove(&spec.effect);
        }
    }
    *displayed = displayed.difference(&changed).union(&added);
}
