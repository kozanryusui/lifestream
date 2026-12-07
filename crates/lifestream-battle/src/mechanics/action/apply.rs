//! Applies elemental outcomes, final caps and status/resource changes.
//!
//! Hit calculation supplies probability and formula decisions. Application
//! produces the next recipient snapshot in status-before-resource order.
//! Resolution commits that snapshot before calculating the next ordered hit.

use super::{
    formula::FormulaAmount,
    hit::{HitApplication, HitDecision, HitInput},
    lucky::LUCKY_HP,
    resistance::Resistance,
    result::{ActorSnapshot, HitOutcome, ResourceKind},
    status::{self, StatusChanges},
};
use crate::{
    combatant::{
        affinities::{ElementSet, ResponseCategory, Responses},
        status::StatusSet,
    },
    status::transitions,
};

use lifestream_formats::battle::action::{ActionDefinition, Formula, Modifier};
use lifestream_formats::{Element, StatusEffect};

/// Standard maximum HP amount, 0x270f points, before the acting 7777 override.
const HP_AMOUNT_CAP: u32 = 9999;
/// Standard maximum MP amount, 0x03e7 points, before the acting 7777 override.
const MP_AMOUNT_CAP: u32 = 999;

/// Produces the final display and recipient snapshot after elemental and immunity rules.
pub(super) fn finish(
    input: &HitInput<'_>,
    protection: &StatusSet,
    definition: &ActionDefinition,
    amount: FormulaAmount,
    mut changes: StatusChanges,
    mut resistance: Resistance,
    decision: HitDecision,
) -> HitApplication {
    let HitDecision {
        mut hit,
        critical,
        physical_hit,
        requested_statuses,
        shielded,
    } = decision;
    if matches!(amount, FormulaAmount::DeathOrRestoration) {
        resistance.response =
            Responses::only(if resistance.response.contains(&ResponseCategory::Absorb) {
                &ResponseCategory::Death
            } else {
                &ResponseCategory::Restore
            });
    }
    let mut after = ActorSnapshot {
        vitals: *input.target.vitals,
        statuses: *input.target.statuses,
        limit: input.target.limit,
    };
    let immune = input
        .target
        .flags
        .nullifies(&definition.damage.calculation.lane);
    if immune {
        resistance.response = Responses::only(&ResponseCategory::Nullify);
    }
    let elements = ElementSet::from_elements(&definition.damage.elements);
    let mut healing = elements.contains(&Element::Restore);
    let mut points = match amount {
        FormulaAmount::Number(points) => points,
        _ => 0,
    };
    let mut no_number = matches!(amount, FormulaAmount::NoNumber);
    if resistance.response.contains(&ResponseCategory::Absorb) {
        healing = !healing;
    } else {
        if resistance.response.contains(&ResponseCategory::Double) {
            points = points.saturating_mul(2);
        }
        if resistance.response.contains(&ResponseCategory::Half) {
            points = points.saturating_add(1) / 2;
        }
    }
    let mut special = None;
    if resistance.response.contains(&ResponseCategory::Death) {
        if !input.target.statuses.contains(&StatusEffect::Death) {
            changes.added.insert(&StatusEffect::Death);
            changes.removed.remove(&StatusEffect::Death);
            resistance.immunity.remove(&StatusEffect::Death);
            no_number = false;
            healing = false;
            special = Some(HitOutcome::Death);
        } else {
            hit = false;
        }
    } else if resistance.response.contains(&ResponseCategory::Restore) {
        changes.added.remove(&StatusEffect::Death);
        healing = true;
        no_number = false;
        special = Some(HitOutcome::FullRestoration);
    } else if resistance.response.contains(&ResponseCategory::Nullify) {
        if !changes
            .added
            .union(&changes.removed)
            .union(&changes.toggled)
            .is_empty()
            || elements.contains(&Element::Earth)
        {
            hit = false;
        }
        changes = Default::default();
        points = 0;
    }
    if definition
        .damage
        .modifiers
        .contains(&Modifier::OnlyOnDeadTargets)
        && !input.target.statuses.contains(&StatusEffect::Death)
        && !resistance.response.reaches_living()
    {
        hit = false;
    }
    if !hit {
        return HitApplication {
            outcome: HitOutcome::Miss,
            after,
            physical_hit,
            secondary_reaction: false,
            hurt_response: false,
            status_death_changed: false,
            shielded: false,
        };
    }
    let mp = definition.damage.modifiers.contains(&Modifier::MPDamage);
    points = points.min(if mp { MP_AMOUNT_CAP } else { HP_AMOUNT_CAP });
    if immune || input.target.statuses.intersects(&StatusSet::AMOUNT_IMMUNE) {
        points = 0;
    }
    if points != 0 && input.source.vitals.hp == LUCKY_HP {
        points = 7777;
    }
    after.statuses = status::apply(input.target.statuses, changes, &resistance.immunity);
    let status_death_changed = after.statuses.contains(&StatusEffect::Death)
        != input.target.statuses.contains(&StatusEffect::Death);
    // Status changes qualify before numeric HP application can add Death.
    let secondary_reaction = (!no_number && !healing)
        || (after.statuses != *input.target.statuses
            && after.statuses.intersects(&requested_statuses));
    if matches!(special, Some(HitOutcome::FullRestoration)) {
        after.vitals.hp = after.vitals.hp_max;
        after.vitals.mp = after.vitals.mp_max;
    }
    if points != 0 {
        let current = if mp {
            u32::from(after.vitals.mp)
        } else {
            after.vitals.hp
        };
        let maximum = if mp {
            u32::from(after.vitals.mp_max)
        } else {
            after.vitals.hp_max
        };
        let next = if healing {
            current.saturating_add(points).min(maximum)
        } else {
            current.saturating_sub(points)
        };
        if mp {
            after.vitals.mp = next as u16;
        } else {
            after.vitals.hp = next;
            if current != 0 && next == 0 {
                after.statuses.insert(&StatusEffect::Death);
            }
        }
    }
    transitions::stabilize(
        &mut after.statuses,
        input.target.statuses,
        &mut after.vitals,
        protection,
    );
    let outcome = if let Some(special) = special {
        special
    } else if no_number {
        HitOutcome::NoNumber
    } else {
        HitOutcome::Amount {
            points,
            resource: if mp {
                ResourceKind::Mp
            } else {
                ResourceKind::Hp
            },
            healing,
            critical: critical
                || (matches!(definition.damage.calculation.formula, Formula::Physical)
                    && definition
                        .damage
                        .modifiers
                        .contains(&Modifier::AlwaysCriticalHit)),
        }
    };
    HitApplication {
        outcome,
        after,
        physical_hit,
        secondary_reaction,
        hurt_response: resistance.response.contains(&ResponseCategory::Death),
        status_death_changed,
        shielded,
    }
}
