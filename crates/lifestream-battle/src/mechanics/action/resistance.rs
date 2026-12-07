//! Combines recipient defense categories with temporary status immunity.
//!
//! Resolution calls this after status probability. The responses combine every
//! matching category; per-status immunity remains available for final application.
//! Actor components retain base defenses throughout the battle.

use super::status::StatusChanges;
use crate::combatant::{
    affinities::{Affinities, ElementSet, ResponseCategory, Responses},
    state::ActorFlags,
    status::StatusSet,
};

use lifestream_formats::battle::action::{ActionDefinition, Modifier};
use lifestream_formats::{Element, StatusEffect};

/// Borrows recipient defense inputs for an ordered hit.
pub(super) struct ResistanceActor<'a> {
    /// Actor-owned base elemental/status defense categories.
    pub affinities: &'a Affinities,
    /// Current recipient status snapshot before application.
    pub statuses: &'a StatusSet,
    /// Actor-owned flags, including [`ActorFlags::death_immune`].
    pub flags: &'a ActorFlags,
    /// Checked AI lane, used by party [`StatusEffect::Death`] removal eligibility.
    pub lane: usize,
}

/// Retains the combined responses and the per-status immunity.
pub(super) struct Resistance {
    /// Every response category that matches the hit's elements or statuses.
    pub response: Responses,
    /// Recipient statuses protected against this hit's additions, removals and toggles.
    pub immunity: StatusSet,
}

/// Combines requested elements/statuses with base and command-dependent defenses.
pub(super) fn calculate(
    definition: &ActionDefinition,
    target: &ResistanceActor<'_>,
    changes: &StatusChanges,
    item: bool,
) -> Resistance {
    if definition
        .damage
        .modifiers
        .contains(&Modifier::IgnoreStatusEffectDefense)
    {
        return Resistance {
            response: Responses::default(),
            immunity: StatusSet::default(),
        };
    }
    let mut immunity = target.affinities.protection;
    if let Some(nullified) = target
        .affinities
        .statuses
        .get(ResponseCategory::Nullify.index())
    {
        immunity.insert_all(nullified);
    }
    if !item {
        if target.statuses.contains(&StatusEffect::Resist) {
            immunity.insert_all(&StatusSet::RESIST_IMMUNITY);
        }
        if target.statuses.contains(&StatusEffect::DeathForce) {
            immunity.insert(&StatusEffect::Death);
        }
    }
    if target.statuses.contains(&StatusEffect::Peerless) {
        immunity.insert_all(&StatusSet::PEERLESS_IMMUNITY);
    }
    if immunity.intersects(&StatusSet::SPEED) {
        immunity.insert_all(&StatusSet::SPEED);
    }
    if target.lane < 3 && changes.removed.contains(&StatusEffect::Death) {
        immunity.remove(&StatusEffect::Death);
    }
    if target.flags.death_immune {
        immunity.insert(&StatusEffect::Death);
    }
    if immunity.contains(&StatusEffect::Death) {
        immunity.insert(&StatusEffect::DeathSentence);
    }
    let mut elements = target.affinities.elements;
    if let Some(absorb) = elements.get_mut(ResponseCategory::Absorb.index()) {
        // Script-added absorb elements join the absorb category.
        absorb.insert_all(&target.affinities.extra_absorb);
        if !item && target.statuses.contains(&StatusEffect::Shield) {
            absorb.insert_all(&ElementSet::SHIELD_ABSORBED);
        }
    }
    if let Some(nullify) = elements.get_mut(ResponseCategory::Nullify.index()) {
        if !item && target.statuses.contains(&StatusEffect::Shield) {
            nullify.insert_all(&ElementSet::SHIELD_NULLIFIED);
        }
        // Poison-element nullification and Poison-status immunity imply each other.
        if nullify.contains(&Element::Poison) || immunity.contains(&StatusEffect::Poison) {
            nullify.insert(&Element::Poison);
            immunity.insert(&StatusEffect::Poison);
        }
    }
    let requested_elements = ElementSet::from_elements(&definition.damage.elements);
    let requested_statuses = changes
        .added
        .union(&changes.removed)
        .union(&changes.toggled);
    let mut response = Responses::default();
    for ((category, elements), statuses) in ResponseCategory::ALL
        .iter()
        .zip(&elements)
        .zip(&target.affinities.statuses)
    {
        let mut status_match = statuses.intersection(&requested_statuses);
        if *category == ResponseCategory::Nullify {
            // Nullification needs a powerless hit whose every requested status is blocked.
            status_match.insert_all(&immunity.intersection(&requested_statuses));
            if definition.damage.power != 0 || status_match != requested_statuses {
                status_match = StatusSet::default();
            }
        }
        if elements.intersects(&requested_elements) || !status_match.is_empty() {
            response.insert(category);
        }
    }
    Resistance { response, immunity }
}
