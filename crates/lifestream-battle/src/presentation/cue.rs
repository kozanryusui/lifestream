//! Schedules ordered and mask-based result reveals on the fixed battle clock.
//!
//! Actor instructions create scope-owned schedules. Scheduling retains result
//! identities, including repeated recipients, and queues due reveals after actor
//! execution. Display consumes pending reveals on a later fixed update. Scope
//! teardown drops schedules, queued reveals and delivery history.

use super::action::ActionPlayback;
use crate::{
    action::result::ResultId,
    actor::program::{ActorProgram, ProgramId, ProgramState},
    combatant::ActorId,
    turn::clock::TimerHolds,
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use std::{collections::VecDeque, num::NonZeroU8};

/// Retains the numeric suppression flag for result workers created by this scope.
#[derive(Component, Default)]
pub(crate) struct ResultCueFlag {
    /// Actor requests set this latch; due reveals capture it until display consumes them.
    pub suppress_numbers: bool,
}

/// Selects the presentation work supplied by a result cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RevealMode {
    /// Plays reactions, sound and impacts with numeric/resource display suppressed.
    Reaction,
    /// Plays the result presentation and commits displayed resource snapshots.
    Result,
    /// Commits numbers and resources while retaining the recipient's current animation.
    Snapshot,
    /// Commits resources and statuses without presentation and removes the recipient from display.
    ///
    /// The recipient shows no number, reaction, sound, impact or message, and
    /// its display eligibility clears on delivery without a disappearance.
    Retire,
    /// Commits resources and statuses without presentation and releases the recipient.
    ///
    /// The recipient shows no number, reaction, sound, impact or message. A
    /// recipient that the action removes from the battle leaves the display on
    /// delivery without a disappearance; other recipients stay displayed.
    Release,
}

/// Retains a due result reveal until display consumes it or its scope retires.
#[derive(Clone)]
pub(crate) struct PendingReveal {
    /// Scheduling invocation identity used to reject work after replacement.
    pub owner: ProgramId,
    /// Resolution-owned occurrence identity retained through delivery.
    pub result: ResultId,
    /// Scope-selected presentation mode captured when the reveal becomes due.
    pub mode: RevealMode,
}

/// Owns queued reveals and delivery history throughout action playback.
#[derive(Component, Default)]
pub(crate) struct ResultDelivery {
    /// Next scope-owned schedule ordinal, advanced before task creation.
    pub next_schedule: u64,
    /// Due reveals retained in scheduling order for the next fixed display pass.
    pub pending: VecDeque<PendingReveal>,
    /// Successfully delivered occurrence identities used to suppress duplicate delivery.
    pub delivered: Vec<ResultId>,
    /// Successfully delivered reaction cues, leaving the matching result eligible for display.
    pub reactions: Vec<ResultId>,
}

/// Retains invocation-owned result timing until its last occurrence is queued.
#[derive(Component)]
pub(crate) struct CueSchedule {
    /// Actor-owned invocation identity checked before advancing the schedule.
    owner: ProgramId,
    /// Scene-owned action scope supplying result flags and delivery storage.
    scope: Entity,
    /// Scope-assigned task ordinal preserving request order independently of entity allocation.
    order: u64,
    /// Remaining battle frames before the next qualifying emission.
    delay: u8,
    /// Nonzero number of battle frames between qualifying emissions.
    interval: NonZeroU8,
    /// Occurrence identities retained in emission order, including repeated recipients.
    results: VecDeque<ResultId>,
    /// Instruction-selected display-only mode, authoritative through this schedule.
    snapshot: bool,
}

/// Schedules actor result requests and reports whether the operation belongs here.
///
/// Ordered requests retain every group-zero occurrence. Mask requests retain the
/// first occurrence of each target in actor order. Snapshot requests retain the
/// reacting actor's first occurrence, or the source's first target occurrence.
/// Zero intervals fail before a
/// schedule or cue flag changes. Enemy Frog suppresses the flagged eight-tick mask request.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    actor: &ActorId,
    operation: &ActorPresentation,
    playback: &ActionPlayback,
    flag: &mut ResultCueFlag,
    delivery: &mut ResultDelivery,
    frog_enemy: bool,
) -> Result<bool> {
    let snapshot = matches!(operation, ActorPresentation::ResultSnapshot { .. });
    let (delay, interval, ordered, suppress_numbers) = match operation {
        ActorPresentation::DisplayResults { delay, interval } => (
            *delay,
            NonZeroU8::new(*interval).context("ordered result interval is zero")?,
            true,
            false,
        ),
        ActorPresentation::TargetEvent { delay }
        | ActorPresentation::TargetEventWithoutCue { delay } => {
            let suppress_numbers = matches!(operation, ActorPresentation::TargetEvent { .. });
            if suppress_numbers && frog_enemy && *delay == 8 {
                flag.suppress_numbers = true;
                return Ok(true);
            }
            (*delay, NonZeroU8::MIN, false, suppress_numbers)
        }
        ActorPresentation::ResultSnapshot { delay } => (*delay, NonZeroU8::MIN, false, false),
        _ => return Ok(false),
    };
    let order = delivery.next_schedule;
    let next_schedule = order
        .checked_add(1)
        .context("result schedule ordinal exhausted")?;
    let result = playback
        .resolved
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    let group = result
        .groups
        .first()
        .context("result cue group is absent")?;
    ensure!(
        !group.hits.is_empty(),
        "result cue group has no occurrences"
    );
    let results = if snapshot {
        let target = if *owner == playback.source {
            playback
                .plan
                .targets
                .first()
                .context("snapshot target is absent")?
        } else {
            actor
        };
        let hit = group
            .hits
            .iter()
            .find(|hit| hit.target == *target)
            .context("snapshot target has no result occurrence")?;
        VecDeque::from([hit.id.clone()])
    } else if ordered {
        group.hits.iter().map(|hit| hit.id.clone()).collect()
    } else {
        let mut targets = playback.plan.targets.clone();
        targets.sort_by_key(|target| target.value);
        let mut selected = VecDeque::new();
        for target in &targets {
            let hit = group
                .hits
                .iter()
                .find(|hit| hit.target == *target)
                .context("mask cue target has no result occurrence")?;
            selected.push_back(hit.id.clone());
        }
        selected
    };
    delivery.next_schedule = next_schedule;
    if !snapshot {
        flag.suppress_numbers = suppress_numbers;
    }
    commands.spawn((
        CueSchedule {
            owner: *owner,
            scope,
            order,
            delay,
            interval,
            results,
            snapshot,
        },
        ChildOf(scope),
    ));
    Ok(true)
}

/// Queues due reveals after actor execution and movement in [`FixedUpdate`].
///
/// The birth update counts as age zero. A delay of N emits on age N; interval I
/// emits every I updates afterward. Display starts on a later update. Paused
/// scenes retain clocks, and replaced or faulted invocations drop their schedules.
pub(crate) fn advance(
    mut commands: Commands,
    mut schedules: Query<(Entity, &mut CueSchedule)>,
    programs: Query<(&ActorProgram, &ProgramState)>,
    mut scopes: Query<(&ResultCueFlag, &mut ResultDelivery, &ChildOf)>,
    holds: Query<&TimerHolds>,
) {
    for (_, mut delivery, _) in &mut scopes {
        delivery.pending.retain(|reveal| {
            programs
                .get(reveal.owner.actor)
                .is_ok_and(|(program, state)| {
                    program.id == reveal.owner && !matches!(state, ProgramState::Fault { .. })
                })
        });
    }
    let mut ordered: Vec<_> = schedules
        .iter()
        .map(|(entity, schedule)| (schedule.scope.to_bits(), schedule.order, entity))
        .collect();
    ordered.sort_unstable_by_key(|(scope, order, _)| (*scope, *order));
    for (_, _, entity) in ordered {
        let Ok((_, mut schedule)) = schedules.get_mut(entity) else {
            continue;
        };
        let valid = programs
            .get(schedule.owner.actor)
            .is_ok_and(|(program, state)| {
                program.id == schedule.owner && !matches!(state, ProgramState::Fault { .. })
            });
        if !valid {
            commands.entity(entity).despawn();
            continue;
        }
        let Ok((flag, mut delivery, parent)) = scopes.get_mut(schedule.scope) else {
            commands.entity(entity).despawn();
            continue;
        };
        if holds.get(parent.parent()).is_ok_and(|holds| holds.paused) {
            continue;
        }
        if schedule.delay != 0 {
            schedule.delay -= 1;
            continue;
        }
        if let Some(result) = schedule.results.pop_front() {
            let mode = if schedule.snapshot {
                RevealMode::Snapshot
            } else if flag.suppress_numbers {
                RevealMode::Reaction
            } else {
                RevealMode::Result
            };
            // Each target event replays the reaction and its sound, as for a second hit
            // of a two-hit attack; a delivered result still plays once.
            let delivered = delivery.delivered.contains(&result);
            if !delivered
                && !delivery
                    .pending
                    .iter()
                    .any(|pending| pending.result == result && pending.mode == mode)
            {
                delivery.pending.push_back(PendingReveal {
                    owner: schedule.owner,
                    result,
                    mode,
                });
            }
        }
        if schedule.results.is_empty() {
            commands.entity(entity).despawn();
        } else {
            schedule.delay = schedule.interval.get() - 1;
        }
    }
}
