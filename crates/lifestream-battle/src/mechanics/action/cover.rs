//! Selects party interception before recipient hit calculation.
//!
//! Resolution supplies candidates in party lane order. Selection checks the
//! action and live actor eligibility, rolls each eligible candidate's chance,
//! then chooses among successful candidates using the gameplay random stream.

use super::target::FormationGroup;
use crate::combatant::{status::StatusSet, ActorId};

use bevy::prelude::*;
use lifestream_formats::battle::action::{ActionDefinition, StatLane, StatusDefinition};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};

/// Borrows action and original-recipient eligibility for Cover selection.
pub(super) struct CoverInput<'a> {
    /// Prepared action supplying power, damage lane, status changes and effect selector.
    pub definition: &'a ActionDefinition,
    /// Resolution-owned acting identity, excluded from candidate selection.
    pub source: &'a ActorId,
    /// Resolution-owned original recipient, excluded from candidate selection.
    pub target: &'a ActorId,
    /// Original recipient's formation-side group.
    pub group: &'a FormationGroup,
    /// Original target mask cardinality; Cover requires a recipient count of one.
    pub recipients: usize,
    /// Command-owned raw scene-attack family, whose indexed effects prevent interception.
    pub scene_attack: bool,
    /// Original recipient's party membership from the accepted roster.
    pub party: bool,
}

/// Borrows a party actor's live interception eligibility for this hit.
pub(super) struct CoverCandidate<'a> {
    /// Actor-owned party lane determining chance-roll order, from zero through two.
    pub lane: usize,
    /// Accepted roster entity receiving the intercepted hit.
    pub entity: Entity,
    /// Accepted roster identity retained in the hit result.
    pub actor: &'a ActorId,
    /// Actor-owned formation-side group, requiring a match with the original recipient.
    pub group: &'a FormationGroup,
    /// Actor-owned live statuses; [`StatusSet::COVER_BLOCKING`] prevents interception.
    pub statuses: &'a StatusSet,
    /// Loadout-owned activation percentage in the range zero through 100.
    pub percent: u8,
    /// Live targeting or transformation state preventing interception.
    pub unavailable: bool,
}

/// Selects an interceptor after lane-ordered chance rolls and a byte-scaled ordinal draw.
pub(super) fn select<'a>(
    input: &CoverInput<'_>,
    mut candidates: Vec<CoverCandidate<'a>>,
    random: &mut SmallRng,
) -> Option<(Entity, &'a ActorId)> {
    let frog_change = matches!(&input.definition.statuses,
        StatusDefinition::Change { effects, .. } if effects.contains(&StatusEffect::Frog));
    if !input.party
        || input.target == input.source
        || input.recipients != 1
        || input.definition.damage.power == 0
        || !matches!(input.definition.damage.calculation.lane, StatLane::Physical)
        || frog_change
        || (input.scene_attack && input.definition.presentation.effect.is_some())
    {
        return None;
    }
    candidates.sort_by_key(|candidate| candidate.lane);
    let selected: Vec<_> = candidates
        .iter()
        .filter(|candidate| {
            !candidate.unavailable
                && candidate.percent != 0
                && candidate.actor != input.source
                && candidate.actor != input.target
                && candidate.group == input.group
                && !candidate.statuses.intersects(&StatusSet::COVER_BLOCKING)
                && u16::from(random.random::<u8>()) * 100 / 256 < u16::from(candidate.percent)
        })
        .collect();
    if selected.is_empty() {
        return None;
    }
    let ordinal = usize::from(random.random::<u8>()) * selected.len() / 256;
    selected
        .get(ordinal)
        .map(|candidate| (candidate.entity, candidate.actor))
}
