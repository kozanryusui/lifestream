//! Writes the display levels from the live combat state.
//!
//! These systems are the only place where live statuses, HP, MP and removals
//! reach presentation: setup copies them into
//! [`DisplayedActor`], the settled action boundary publishes them, and playback
//! recovery restores them after a cancellation or fault. Hit-level values reach
//! presentation through resolution's result rows instead.

use crate::{
    action::target::TargetRelations,
    combatant::{
        state::LiveVitals,
        status::{StatusSet, StatusState},
    },
    presentation::{
        action::ActivePlayback,
        resources::{DisplayedActor, DisplayedValues, MaximaDue, RemovalSettled, SettledDisplay},
    },
    turn::{clock::TimerHolds, command::ActiveCommand},
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Reports whether the scene stands at a settled action boundary.
///
/// The boundary holds while no command is active, no action playback runs and
/// the scene is not paused. Every action-end level is written only here:
/// [`settle_status`], [`settle_removal`] and
/// [`status::settle`](crate::status::settle) run under this condition, so they
/// settle in the same frame.
pub(crate) fn action_settled(
    scenes: Query<(&TimerHolds, &ActiveCommand), Without<ActivePlayback>>,
) -> bool {
    scenes
        .single()
        .is_ok_and(|(holds, active)| !holds.paused && active.current.is_none())
}

/// Publishes live statuses, HP and MP after action completion and formation dispatch in [`FixedUpdate`].
///
/// AI writes and casting costs remain mechanical during playback. Once playback
/// releases its result snapshots and no command is active, this pass makes their
/// final values authoritative for display. It writes the action-end level
/// ([`DisplayedActor::settled`]) and the hit-level HP and MP of every actor. The
/// hit-level statuses take the live statuses only on a presentation refresh
/// (see [`refreshed`]), which also counts in [`DisplayedActor::refreshes`]. A
/// resolved command waiting for its playback to start therefore keeps its
/// statuses and costs hidden. It runs only at [`action_settled`] boundaries.
/// Results publish their recipients' HP and MP earlier, at their delayed
/// commits. Maxima publish only for actors marked with [`MaximaDue`].
pub(crate) fn settle_status(
    mut commands: Commands,
    mut actors: Query<(
        Entity,
        &StatusState,
        &LiveVitals,
        &mut DisplayedActor,
        Has<MaximaDue>,
    )>,
) {
    for (entity, statuses, vitals, mut displayed, maxima) in &mut actors {
        // `status::settle` runs after this system, so the settled set still holds
        // the statuses of the preceding boundary.
        if refreshed(&statuses.settled, &statuses.current) {
            displayed.snapshot.statuses = statuses.current;
            displayed.detail = statuses.current;
            displayed.refreshes = displayed.refreshes.wrapping_add(1);
        }
        displayed.snapshot.vitals.hp = vitals.0.hp;
        displayed.snapshot.vitals.mp = vitals.0.mp;
        if maxima {
            displayed.snapshot.vitals.hp_max = vitals.0.hp_max;
            displayed.snapshot.vitals.mp_max = vitals.0.mp_max;
            commands.entity(entity).remove::<MaximaDue>();
        }
        displayed.settled.mp = vitals.0.mp;
    }
}

/// Reports whether a settled status change refreshes an actor's hit-level statuses.
///
/// The original refreshes the hit level after these action-end transitions:
///
/// | Transition | Refresh |
/// | --- | --- |
/// | Death added | Always |
/// | Numb, Shield, Peerless, Regen, Reflect or Manipulate removed | Always |
/// | Sleep, Stop, Petrify or Paralysis removed | When the lowest removed of them, in status bit order, is not Petrify |
///
/// Other entries and exits, such as Poison, Barrier or Death Sentence expiry or
/// an AI status write, keep the hit-level statuses until the next refresh or hit.
fn refreshed(before: &StatusSet, after: &StatusSet) -> bool {
    let removed = |effect: &StatusEffect| before.contains(effect) && !after.contains(effect);
    if after.contains(&StatusEffect::Death) && !before.contains(&StatusEffect::Death) {
        return true;
    }
    if [
        StatusEffect::Numb,
        StatusEffect::Shield,
        StatusEffect::Peerless,
        StatusEffect::Regenerate,
        StatusEffect::Reflect,
        StatusEffect::Manipulate,
    ]
    .iter()
    .any(removed)
    {
        return true;
    }
    // One handler serves these four exits and runs once, for the lowest removed bit.
    let mut immobile = [
        StatusEffect::Sleep,
        StatusEffect::Stop,
        StatusEffect::Petrify,
        StatusEffect::Paralysis,
    ];
    immobile.sort_by_key(|effect| *effect as u8);
    immobile
        .iter()
        .find(|effect| removed(effect))
        .is_some_and(|effect| *effect != StatusEffect::Petrify)
}

/// Settles actor removals after action completion in [`FixedUpdate`].
///
/// Resolution excludes a removed member at action start; its panel row, command
/// window and gauge stay until the removing action's playback ends, like the
/// original's party removal at the action boundary. It runs only at
/// [`action_settled`] boundaries.
pub(crate) fn settle_removal(
    mut commands: Commands,
    actors: Query<(Entity, &TargetRelations), Without<RemovalSettled>>,
) {
    for (actor, relations) in &actors {
        if relations.excluded {
            commands.entity(actor).insert(RemovalSettled);
        }
    }
}

/// Initializes displayed actor values in [`Last`] after combat and AI setup.
pub(crate) fn initialize(
    mut commands: Commands,
    mut actors: Query<(Entity, &LiveVitals, &mut StatusState), Without<DisplayedActor>>,
) {
    for (entity, vitals, mut statuses) in &mut actors {
        // Setup statuses count as settled, so the first boundary refreshes only changes.
        statuses.settled = statuses.current;
        commands.entity(entity).insert(DisplayedActor {
            snapshot: live_snapshot(vitals, &statuses),
            settled: SettledDisplay { mp: vitals.0.mp },
            detail: statuses.current,
            refreshes: 0,
            final_death: false,
        });
    }
}

/// Copies the live combat values into a hit-level snapshot.
///
/// Setup and playback recovery after a cancellation or fault use it; no other
/// display path may copy live values.
pub(crate) fn live_snapshot(vitals: &LiveVitals, statuses: &StatusState) -> DisplayedValues {
    DisplayedValues {
        vitals: vitals.0,
        statuses: statuses.current,
    }
}

/// Copies the live statuses for a hit delivery.
///
/// At each hit the original refreshes the recipient's detail statuses from the
/// statuses that resolution left, so they can show statuses of later hits of the
/// same action. Hit delivery is the only caller.
pub(crate) fn hit_statuses(statuses: &StatusState) -> StatusSet {
    statuses.current
}
