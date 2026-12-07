//! Accumulates status-driven HP and commits it between actions.
//!
//! Actor components own fractional and pending HP changes. Eligible timer steps
//! drive accumulation; an idle command boundary commits HP to combat and
//! displayed HP together. Until then, the party panel adds the uncommitted
//! progress to the shown HP. Lethal drain queues self-death for the AI reaction owner.

use super::actor_rate;
use crate::{
    action::target::TargetingPolicy,
    combatant::{state::LiveVitals, status::StatusState, ActorId, ActorIdentity},
    presentation::resources::DisplayedActor,
    turn::{
        clock::{TimerHolds, TimerPolicy, TimerSteps},
        command::ActiveCommand,
    },
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Retains actor HP progress across action playback until the next idle boundary.
#[derive(Component, Default, Debug)]
pub(crate) struct PeriodicHp {
    /// Timer-owned HP fraction in `0..0x8000`, carried after signed Q15 accumulation.
    fraction: i64,
    /// Timer-owned HP points awaiting commit, bounded by the actor's maximum HP.
    pending: i64,
    /// Timer-owned signed Q15 HP progress since the last commit, excluding the carried fraction.
    unapplied: i64,
}

impl PeriodicHp {
    /// Returns the signed HP points that the party panel adds to the displayed HP before a commit.
    ///
    /// The panel shows committed HP plus this value every tick, so drain and
    /// regeneration move the number while actions hold the commit back.
    pub(crate) fn preview(&self) -> i64 {
        self.unapplied >> 15
    }
}

/// Retains lethal status changes until the AI owner dispatches self-death scripts.
#[derive(Component, Default)]
pub(crate) struct PeriodicDeaths {
    /// Timer-produced actor identities, sorted by AI lane during dispatch before command admission.
    pub pending: Vec<ActorId>,
}

/// Accumulates periodic HP after ATB and commits it before status transitions.
///
/// [`StatusEffect::Regenerate`] and [`StatusEffect::DualDrain`] contribute opposite `maximum HP >> 5` steps. Their
/// combination cancels. Captivity mode 1 contributes the drain condition while
/// [`StatusEffect::Imprisoned`] is active; combining it with [`StatusEffect::DualDrain`]
/// preserves the drain amount. Actor status rates supply Q15 progress; explicit pause
/// holds all state. Active commands retain pending deltas until release. HP zero
/// produces [`StatusEffect::Death`] immediately, including an exact-zero drain result.
pub(crate) fn advance(
    mut roots: Query<(
        &TimerPolicy,
        &TimerHolds,
        &TimerSteps,
        &TargetingPolicy,
        &ActiveCommand,
        &mut PeriodicDeaths,
    )>,
    mut actors: Query<(
        &ActorIdentity,
        &mut StatusState,
        &mut LiveVitals,
        &mut PeriodicHp,
        Option<&mut DisplayedActor>,
    )>,
) {
    let Ok((policy, holds, steps, targeting, active, mut deaths)) = roots.single_mut() else {
        return;
    };
    if holds.paused {
        return;
    }
    let commit = active.current.is_none() && !holds.phase.any();
    for (identity, mut statuses, mut vitals, mut hp, displayed) in &mut actors {
        if statuses.current.contains(&StatusEffect::Death) {
            hp.pending = 0;
            hp.unapplied = 0;
            continue;
        }
        // Drain and Regen start with the statuses settled at the last action boundary.
        let settled = &statuses.settled;
        let drain = settled.contains(&StatusEffect::DualDrain)
            || (targeting.captivity_mode == 1 && settled.contains(&StatusEffect::Imprisoned));
        let direction = i64::from(settled.contains(&StatusEffect::Regenerate)) - i64::from(drain);
        let rate = i64::from(policy.base)
            * i64::from(steps.count)
            * i64::from(actor_rate(&statuses.settled, targeting));
        // Native HP progress multiplies maximum HP >> 5 by the status rate and divides by 0x8000.
        // Two eligible steps, a u32 base and a u32 HP maximum keep this signed product within i64.
        let progress = rate * i64::from(vitals.0.hp_max >> 5) * direction;
        let total = hp.fraction + progress;
        hp.fraction = total & 0x7fff;
        let maximum = i64::from(vitals.0.hp_max);
        hp.pending = (hp.pending + (total >> 15)).clamp(-maximum, maximum);
        // The preview bound keeps the sum within i64 while actions hold the commit back.
        hp.unapplied = (hp.unapplied + progress).clamp(-maximum << 15, maximum << 15);
        if !commit {
            continue;
        }
        hp.unapplied = 0;
        if hp.pending == 0 {
            continue;
        }
        let delta = hp.pending;
        vitals.0.hp = (i64::from(vitals.0.hp) + delta).clamp(0, maximum) as u32;
        hp.pending = 0;
        // The panel stops adding the preview now, so displayed HP takes the commit in
        // the same update; a later settled boundary would show a drop until then.
        if let Some(mut displayed) = displayed {
            displayed.snapshot.vitals.hp = vitals.0.hp;
        }
        let lethal = delta < 0 && vitals.0.hp == 0;
        if lethal {
            statuses.current.insert(&StatusEffect::Death);
            deaths.pending.push(identity.id);
        }
    }
}
