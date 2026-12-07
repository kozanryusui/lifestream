//! Retains actors waiting for player selection or automatic command submission.
//!
//! ATB appends identities at threshold crossings in AI lane order. Command
//! submission consumes them; the scene root owns both queues until teardown.

use crate::combatant::ActorId;

use bevy::prelude::*;
use std::collections::VecDeque;

/// Holds readiness until command submission accepts or retires the actor.
#[derive(Component, Default)]
pub(crate) struct ReadyActors {
    /// Actor identities awaiting player selection, in readiness order.
    pub player: VecDeque<ActorId>,
    /// Actor identities awaiting scripted command selection, in readiness order.
    pub automatic: VecDeque<ActorId>,
}
