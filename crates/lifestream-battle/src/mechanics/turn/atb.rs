//! Advances actor ATB gauges and emits readiness on the fixed battle clock.
//!
//! Actor entities own their gauges. Two 60 Hz timer steps run per 30 Hz fixed
//! tick before command selection. Threshold crossings append actor identities
//! to scene-owned readiness queues; presentation reads the retained fill.
//! Eligible step counts drive status clocks afterward under the same timer holds.

use super::{
    clock::{TimerHolds, TimerPolicy, TimerSteps},
    prompt::CommandPrompt,
    ready::ReadyActors,
};
use crate::action::target::TargetingPolicy;
use crate::combatant::{
    limit::LimitGauge,
    modifiers::StatModifiers,
    state::{ActorFlags, AiActor, CombatStats},
    status::{StatusSet, StatusState},
    ActorIdentity,
};
use crate::mode::BattleMode;
use crate::presentation::resources::RemovalSettled;

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Retains actor-owned ATB progress until command execution resets it.
#[derive(Component)]
pub(crate) struct AtbState {
    /// Turn state of the gauge.
    pub gauge: AtbGauge,
    /// Limit readiness boost multiplies the increment by four until the next threshold crossing.
    pub limit_boost: bool,
}

/// Selects the turn state of an ATB gauge.
///
/// | Variant | Raw gauge | Entered by |
/// |---|---|---|
/// | [`Self::Filling`] | below `0xffff` | construction, [`Self::end_turn`] |
/// | [`Self::Ready`] | `0xffff` | [`advance`] at the threshold, a released commitment |
/// | [`Self::Committed`] | `0xffff` | player submission, automatic admission |
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AtbGauge {
    /// Rises on timer steps.
    Filling {
        /// Gauge units below `0xffff`.
        fill: u16,
    },
    /// Waits for command submission.
    Ready,
    /// A submitted command owns the turn; the gauge does not advance.
    Committed,
}

impl AtbGauge {
    /// Maps a raw gauge value; `0xffff` maps to [`Self::Ready`].
    pub fn from_fill(fill: u16) -> Self {
        if fill == u16::MAX {
            Self::Ready
        } else {
            Self::Filling { fill }
        }
    }

    /// Returns the raw gauge value that presentation and inspection show.
    pub fn fill(&self) -> u16 {
        match self {
            Self::Filling { fill } => *fill,
            Self::Ready | Self::Committed => u16::MAX,
        }
    }

    /// Ends the turn and restarts the gauge at zero.
    pub fn end_turn(&mut self) {
        *self = Self::Filling { fill: 0 };
    }
}

/// Computes an actor's increment per 60 Hz timer step from its statuses and captivity mode.
///
/// Captivity mode 2 permits gauge progress; the other modes immobilize the actor.
pub(crate) fn increment(
    policy: &TimerPolicy,
    lane: usize,
    stats: &CombatStats,
    status: &StatusSet,
    captivity_mode: u8,
) -> u32 {
    if [
        StatusEffect::Death,
        StatusEffect::Stop,
        StatusEffect::Sleep,
        StatusEffect::Petrify,
        StatusEffect::Paralysis,
    ]
    .iter()
    .any(|effect| status.contains(effect))
    {
        return 0;
    }
    if captivity_mode != 2 && status.contains(&StatusEffect::Imprisoned) {
        return 0;
    }
    let multiplier = if status.contains(&StatusEffect::Slow) {
        1
    } else if status.contains(&StatusEffect::Haste) {
        4
    } else {
        2
    };
    let dexterity = u32::from(stats.dexterity) + if lane < 3 { 0x32 } else { 0 };
    policy
        .base
        .saturating_mul(multiplier)
        .saturating_mul(dexterity)
        / policy.dexterity_denominator.get()
}

/// Advances timers in [`FixedUpdate`] before command selection and resolution.
///
/// Each timer step also raises displayed Limit gauges, including steps where timers hold.
/// Explicit pause stops both.
pub(crate) fn advance(
    mut scenes: Query<(
        &TimerPolicy,
        &TargetingPolicy,
        &mut TimerHolds,
        &mut ReadyActors,
        &mut CommandPrompt,
        &mut TimerSteps,
        Option<&BattleMode>,
    )>,
    mut actors: Query<(
        Entity,
        &ActorIdentity,
        &AiActor,
        &CombatStats,
        &StatusState,
        &ActorFlags,
        Has<RemovalSettled>,
        &mut AtbState,
        Option<&StatModifiers>,
        Option<&mut LimitGauge>,
    )>,
) {
    let Ok((policy, targeting, mut holds, mut ready, mut prompt, mut steps, mode)) =
        scenes.single_mut()
    else {
        return;
    };
    let duel = mode.and_then(BattleMode::duel);
    steps.count = 0;
    if holds.paused {
        return;
    }
    let mut order: Vec<_> = actors
        .iter()
        .map(|(entity, _, ai, ..)| (usize::from(&ai.slot), entity))
        .collect();
    order.sort_by_key(|(lane, _)| *lane);
    // Two timer steps per 30 Hz fixed tick preserve 60 Hz gauge timing.
    for _ in 0..2 {
        holds.prompt = prompt.advance(policy.base);
        steps.held = holds.active(policy);
        if !steps.held {
            steps.count += 1;
            for (lane, entity) in &order {
                let Ok((_, identity, _, stats, statuses, flags, removed, mut gauge, modifiers, _)) =
                    actors.get_mut(*entity)
                else {
                    continue;
                };
                // Dexterity percentages, such as a transformation's, change the timer rate.
                let mut stats = stats.clone();
                if let Some(modifiers) = modifiers {
                    stats.dexterity = modifiers.timer_dexterity(stats.dexterity);
                }
                // A removed party member's gauge stops once the removing action ends. A
                // captured member keeps its gauge until Imprisoned settles at the action
                // boundary.
                let AtbGauge::Filling { fill } = gauge.gauge else {
                    continue;
                };
                if (*lane >= 4 && !flags.ai_controlled) || (*lane < 3 && removed) {
                    continue;
                }
                // A manipulated enemy waits for its controller's turns instead of its own.
                if *lane >= 4 && statuses.settled.contains(&StatusEffect::Manipulate) {
                    continue;
                }
                // The gauge runs at the rate of the statuses settled at the last action
                // boundary, so a Stop or a Death keeps it running until the action ends.
                let rate = increment(
                    policy,
                    *lane,
                    &stats,
                    &statuses.settled,
                    targeting.captivity_mode,
                )
                .saturating_mul(if gauge.limit_boost { 4 } else { 1 });
                let fill = u32::from(fill)
                    .saturating_add(rate)
                    .min(u32::from(u16::MAX));
                gauge.gauge = AtbGauge::from_fill(fill as u16);
                if gauge.gauge == AtbGauge::Ready {
                    prompt.observe_readiness();
                    gauge.limit_boost = false;
                    if *lane < 3
                        && !flags.ai_controlled
                        && !statuses.settled.contains(&StatusEffect::Confusion)
                        && !statuses.settled.contains(&StatusEffect::Berserk)
                    {
                        // No member becomes ready for a command once the battle is decided.
                        if !holds.decided {
                            ready.player.push_back(identity.id);
                        }
                    } else {
                        ready.automatic.push_back(identity.id);
                    }
                }
            }
        }
        // Displayed Limit gauges rise 4 units per timer step toward their target after the
        // timer gauges advance, also while timers hold. A gauge that becomes full
        // quadruples the timer increment from the next step until the next readiness.
        for (_, _, _, _, _, _, _, mut gauge, _, limit) in &mut actors {
            let Some(mut limit) = limit else {
                continue;
            };
            // The final duel fills the displayed gauge from elapsed time instead of damage
            // until the actor uses a Limit; after that the gauge fills from damage.
            if let Some(duel) = duel.filter(|_| limit.uses == 0) {
                limit.target = duel.limit_target();
            }
            if limit.displayed < limit.target {
                limit.displayed = limit.displayed.saturating_add(4).min(limit.target);
                if limit.displayed == u8::MAX {
                    gauge.limit_boost = true;
                }
            }
        }
    }
}
