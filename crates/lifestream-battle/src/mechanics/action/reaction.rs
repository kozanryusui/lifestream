//! Collects per-actor reaction requests after ordered hit application.
//!
//! Resolution aggregates hit occurrences in AI-lane order. The scene queue keeps
//! requests until the AI host consumes them. Death entry takes precedence over
//! successful-hit reactions for each actor; presentation retains every hit.
//!
//! Slash passes, reel strikes, follow-up attacks and Quadra Magic casts are
//! passes of one action, so an actor reacts once after the last pass. The
//! queue holds the requests of the earlier passes and the last pass merges
//! them per actor.

use super::result::{ActionId, ActionResult, HitOutcome};
use crate::combatant::ActorId;
use lifestream_formats::StatusEffect;

use bevy::prelude::*;
use lifestream_formats::battle::action::Modifier;
use std::collections::VecDeque;

/// Selects the target reaction associated with the definition's action flag.
#[derive(Debug)]
pub(crate) enum SecondaryReaction {
    /// Kind 4 follows a successful hit when action flag 0x04 is clear.
    DarknessSensitive,
    /// Kind 5 follows a successful hit when action flag 0x04 is set.
    Ordinary,
}

/// Selects death entry or the successful-hit reaction sequence for an actor.
#[derive(Debug)]
pub(crate) enum ReactionTrigger {
    /// Kind 3 handles the actor's death-entry latch.
    Death,
    /// Kind 2 handles a successful non-self result before an optional second reaction.
    Successful {
        /// Definition-selected kind 4 or 5, present when a hit qualifies for it.
        secondary: Option<SecondaryReaction>,
    },
}

/// Retains an action's per-actor reaction until the AI host dispatches it.
#[derive(Debug)]
pub(crate) struct ReactionRequest {
    /// Resolution identity allowing the host to retain this action's context.
    pub action: ActionId,
    /// Acting identity supplied to the target's attacker history.
    pub source: ActorId,
    /// Recipient identity selected after aggregating the action's hit occurrences.
    pub target: ActorId,
    /// Death entry or successful-hit sequence selected by resolution.
    pub trigger: ReactionTrigger,
}

/// Retains resolution-produced requests in action and AI-lane order.
#[derive(Component, Default)]
pub(crate) struct ReactionQueue {
    /// Requests awaiting AI dispatch; scene teardown drops outstanding work.
    pub pending: VecDeque<ReactionRequest>,
    /// Requests of passes that another pass of the same action follows, at most
    /// one per actor; the last pass merges them into its requests.
    pub held: Vec<ReactionRequest>,
    /// Actors that reacted to a successful hit in the current reaction chain.
    ///
    /// An action of scheduling class 2 or higher starts a chain with its acting
    /// actor. Counter materia (class 1) and enemy reaction scripts (class 0)
    /// continue it, so an actor in the chain neither runs its successful-hit
    /// scripts nor fires counters again: an enemy's counter attack cannot be
    /// countered. Death entries are not gated.
    pub reacted: Vec<ActorId>,
}

/// Aggregates an actor's hit occurrences into its reaction sequence.
///
/// Resolution calls this in AI-lane order after all action hits commit. Excluded
/// actors are omitted by the caller. The AI host checks live reaction-blocking
/// statuses and the death-entry latch when it consumes the request.
pub(super) fn collect(
    action: &ActionId,
    source: &ActorId,
    target: &ActorId,
    result: &ActionResult,
) -> Option<ReactionRequest> {
    let mut death = false;
    let mut successful = false;
    let mut secondary = false;
    for hit in result.groups.iter().flat_map(|group| &group.hits) {
        if hit.target != *target {
            continue;
        }
        death |= hit.after.statuses.contains(&StatusEffect::Death);
        successful |= !matches!(hit.outcome, HitOutcome::Miss);
        secondary |= hit.secondary_reaction;
    }
    let trigger = if death {
        ReactionTrigger::Death
    } else if successful && source != target {
        ReactionTrigger::Successful {
            secondary: secondary.then(|| {
                if result
                    .definition
                    .damage
                    .modifiers
                    .contains(&Modifier::AffectedByDarkness)
                {
                    SecondaryReaction::DarknessSensitive
                } else {
                    SecondaryReaction::Ordinary
                }
            }),
        }
    } else {
        return None;
    };
    Some(ReactionRequest {
        action: *action,
        source: *source,
        target: *target,
        trigger,
    })
}

/// Merges an actor's reaction requests of two passes of the same command.
///
/// The result carries `action`. Death entry in either pass takes precedence;
/// otherwise the actor reacts to a successful hit with the later secondary
/// reaction, or the earlier one when the later pass has none.
pub(super) fn merge(
    earlier: Option<ReactionRequest>,
    later: Option<ReactionRequest>,
    action: &ActionId,
) -> Option<ReactionRequest> {
    let (earlier, later) = match (earlier, later) {
        (None, None) => return None,
        (Some(request), None) | (None, Some(request)) => {
            return Some(ReactionRequest {
                action: *action,
                ..request
            });
        }
        (Some(earlier), Some(later)) => (earlier, later),
    };
    let trigger = match (earlier.trigger, later.trigger) {
        (
            ReactionTrigger::Successful { secondary: first },
            ReactionTrigger::Successful { secondary },
        ) => ReactionTrigger::Successful {
            secondary: secondary.or(first),
        },
        (ReactionTrigger::Death, _) | (_, ReactionTrigger::Death) => ReactionTrigger::Death,
    };
    Some(ReactionRequest {
        action: *action,
        source: later.source,
        target: later.target,
        trigger,
    })
}
