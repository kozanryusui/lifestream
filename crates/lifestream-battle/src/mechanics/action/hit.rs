//! Calculates recipient hit outcomes in mechanics order.
//!
//! Resolution supplies live snapshots for each ordered hit. Status probability
//! precedes accuracy and the amount formula; final status changes precede HP/MP
//! changes. The returned snapshot is authoritative for later hits and playback.

use super::{
    accuracy::{self, AccuracyActor, AccuracyEffects, AccuracyInput, ControlGate},
    additional::{HitContext, HitEffect},
    apply,
    formula::{
        self, DamageInput, FormulaActor, FormulaAmount, PersistentAmounts, SelectionEffects,
    },
    resistance::{self, ResistanceActor},
    result::{ActorSnapshot, HitOutcome, ResolutionFailure},
    status::{self, StatusInput},
};
use crate::combatant::{
    affinities::{Affinities, ResponseCategory, Responses},
    state::{ActorFlags, CombatStats, Vitals},
    status::StatusSet,
};

use lifestream_formats::battle::action::{Accuracy, ActionDefinition, Formula, Modifier};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};
use std::{mem::swap, num::NonZeroUsize};

/// Borrows actor-owned hit inputs before this ordered result applies changes.
pub(super) struct HitActor<'a> {
    /// Actor-owned party Limit units before this hit, absent for enemies.
    pub limit: Option<u8>,
    /// Base combat statistics in points.
    pub stats: &'a CombatStats,
    /// Current resource points and maxima.
    pub vitals: &'a Vitals,
    /// Current combat statuses before application.
    pub statuses: &'a StatusSet,
    /// Current actor action and immunity flags.
    pub flags: &'a ActorFlags,
    /// Checked party or enemy AI lane.
    pub lane: usize,
}

/// Retains selection decisions required by recipient hit calculation.
pub(super) struct HitSelection {
    /// Nonempty group recipient count used by probability and amount penalties.
    pub recipients: NonZeroUsize,
    /// Group repeat of a Quadra Magic cast, which halves amounts and status chances.
    pub repeat: bool,
    /// Acting weapon critical bonus in percentage points.
    pub critical_bonus: u8,
    /// Directional decision forcing physical accuracy before additional effects run.
    pub back_hit: bool,
    /// Resolution-selected interception setting physical accuracy chance to 255 before Luck.
    pub covered: bool,
    /// Recipient-owned directional damage multiplier in eighths.
    pub back_multiplier: u8,
    /// Recipient exclusion preventing [`lifestream_formats::StatusEffect::Death`] requests.
    pub excluded: bool,
    /// Resolution-checked Manipulate ownership and recipient eligibility.
    pub control: bool,
    /// The acting actor's accessory raises the Manipulate chance to at least 100.
    pub control_boosted: bool,
    /// Item command identity bypassing [`lifestream_formats::StatusEffect::Shield`], [`lifestream_formats::StatusEffect::Resist`] and [`lifestream_formats::StatusEffect::DeathForce`] defenses.
    pub item: bool,
}

/// Borrows definition and actor inputs for an ordered recipient hit.
pub(super) struct HitInput<'a> {
    /// Prepared mechanics retained for this action.
    pub definition: &'a ActionDefinition,
    /// Formula power, which can exceed the definition's byte range.
    pub power: u32,
    /// Thrown weapon attack plus the thrower's Strength, in points; zero outside Throw.
    pub thrown: u32,
    /// Percentage added to the amount after Barrier, from linked MP Turbo.
    pub bonus: u32,
    /// Acting actor's live values before calculation.
    pub source: HitActor<'a>,
    /// Recipient's live values before calculation.
    pub target: HitActor<'a>,
    /// Group and command decisions owned by action resolution.
    pub selection: HitSelection,
    /// Resolution-owned clock and recipient loadout values for extended amount formulas.
    pub persistent: PersistentAmounts,
    /// Resolution-decoded amount stages, borrowed throughout the ordered hit group.
    pub additional: Option<&'a HitEffect>,
    /// Resolution-owned group and source loadout values latched before this hit.
    pub additional_context: &'a HitContext,
}

/// Retains probability decisions for final hit application.
pub(super) struct HitDecision {
    /// Accuracy success before final elemental and dead-target eligibility.
    pub hit: bool,
    /// Critical roll decision supplied to numeric presentation.
    pub critical: bool,
    /// Physical accuracy success permitting the prospective facing turn.
    pub physical_hit: bool,
    /// Statuses accepted by probability before accuracy adds wake-up removals.
    pub requested_statuses: StatusSet,
    /// Barrier or Magic Barrier halved the formula amount.
    pub shielded: bool,
}

/// Retains hit display, final actor values, facing and reaction decisions.
pub(super) struct HitApplication {
    /// Immutable recipient display chosen by final eligibility and calculation.
    pub outcome: HitOutcome,
    /// Recipient resources and statuses after ordered application.
    pub after: ActorSnapshot,
    /// Physical accuracy success permitting the prospective facing turn.
    pub physical_hit: bool,
    /// Successful amount or requested status transition permitting the second target reaction.
    pub secondary_reaction: bool,
    /// Elemental response requests a hurt stream for a successful no-number result.
    pub hurt_response: bool,
    /// Status application toggles Death before numeric resource changes.
    pub status_death_changed: bool,
    /// Successful hit whose amount Barrier or Magic Barrier halved.
    pub shielded: bool,
}

/// Computes status, accuracy, resistance and amount operations before resource mutation.
pub(super) fn calculate(
    input: &HitInput<'_>,
    affinities: &Affinities,
    random: &mut SmallRng,
) -> Result<HitApplication, ResolutionFailure> {
    let mut definition = input.definition.clone();
    let mut status_roll = status::prepare(
        &StatusInput {
            definition: &definition,
            current: input.target.statuses,
            lane: input.target.lane,
            excluded: input.selection.excluded,
            recipients: input.selection.recipients,
            repeat: input.selection.repeat,
        },
        random,
    );
    let mut resistance = resistance::calculate(
        &definition,
        &ResistanceActor {
            affinities,
            statuses: input.target.statuses,
            flags: input.target.flags,
            lane: input.target.lane,
        },
        &status_roll.changes,
        input.selection.item,
    );
    let requested_statuses = status_roll
        .changes
        .added
        .union(&status_roll.changes.removed)
        .union(&status_roll.changes.toggled);
    let changes = &mut status_roll.changes;
    if resistance.response.contains(&ResponseCategory::Absorb) {
        // Absorption swaps the changes; a Death change becomes a Death or restore response.
        swap(&mut changes.added, &mut changes.removed);
        if changes.added.contains(&StatusEffect::Death) {
            changes.added.remove(&StatusEffect::Death);
            resistance.response = Responses::only(&ResponseCategory::Death);
        }
        if changes.removed.contains(&StatusEffect::Death) {
            changes.removed.remove(&StatusEffect::Death);
            resistance.response = Responses::only(&ResponseCategory::Restore);
        }
    }
    if resistance.response.contains(&ResponseCategory::Death)
        && matches!(
            definition.damage.calculation.formula,
            Formula::CurrentResource | Formula::MaximumResource
        )
        && u32::from(random.random::<u8>()) * 32 / 256 >= u32::from(definition.damage.power)
    {
        resistance.response.remove(&ResponseCategory::Death);
        resistance.response.insert(&ResponseCategory::Nullify);
    }
    if definition.damage.power == 0 {
        let mut accuracy = u16::from(definition.damage.accuracy);
        if resistance.response.contains(&ResponseCategory::Double) {
            accuracy *= 2;
        }
        if resistance.response.contains(&ResponseCategory::Half) {
            accuracy /= 2;
        }
        definition.damage.accuracy = accuracy.min(255) as u8;
    }
    let initial_failure =
        (status_roll.failed && definition.damage.power == 0) || input.target.flags.untouchable;
    let mut hit = !initial_failure;
    let mut critical = false;
    let mut amount = FormulaAmount::NoNumber;
    let mut physical_hit = false;
    let mut shielded = false;
    if !initial_failure {
        let accuracy = accuracy::calculate(
            &AccuracyInput {
                definition: &definition,
                source: AccuracyActor {
                    stats: input.source.stats,
                    statuses: input.source.statuses,
                    lane: input.source.lane,
                },
                target: AccuracyActor {
                    stats: input.target.stats,
                    statuses: input.target.statuses,
                    lane: input.target.lane,
                },
                effects: AccuracyEffects {
                    response: resistance.response,
                    added: changes.added,
                    back_hit: input.selection.back_hit,
                    covered: input.selection.covered,
                    critical_bonus: input.selection.critical_bonus,
                    control: ControlGate {
                        eligible: input.selection.control,
                        boosted: input.selection.control_boosted,
                    },
                    recipients: input.selection.recipients.get(),
                },
            },
            random,
        );
        hit = accuracy.hit;
        // A forced critical presents and doubles like a rolled one for the physical formula.
        critical = accuracy.critical
            || (hit
                && matches!(definition.damage.calculation.formula, Formula::Physical)
                && definition
                    .damage
                    .modifiers
                    .contains(&Modifier::AlwaysCriticalHit));
        physical_hit = hit
            && matches!(
                definition.damage.calculation.accuracy,
                Accuracy::Physical | Accuracy::PhysicalWithoutCritical
            );
        changes.removed.insert_all(&accuracy.removed);
        // Amount calculation still draws its variance after an accuracy miss.
        let formula_active = input.power != 0
            && !matches!(
                definition.damage.calculation.formula,
                Formula::Absent { .. }
            );
        let mut back_hit = input.selection.back_hit;
        if formula_active {
            if let Some(HitEffect::Facing { parameter }) = input.additional {
                // Accuracy and its prospective facing turn precede this damage override.
                critical = false;
                back_hit = u8::from(input.target.flags.facing) == *parameter;
            }
        }
        let power = match input.additional {
            Some(effect) if formula_active => effect.power(
                definition.damage.power,
                input.source.vitals,
                input.additional_context,
            )?,
            _ => input.power,
        };
        let calculated = formula::calculate(
            &DamageInput {
                definition: &definition,
                persistent: &input.persistent,
                power,
                thrown: input.thrown,
                bonus: input.bonus,
                source: FormulaActor {
                    stats: input.source.stats,
                    statuses: input.source.statuses,
                    flags: input.source.flags,
                    vitals: input.source.vitals,
                },
                target: FormulaActor {
                    stats: input.target.stats,
                    statuses: input.target.statuses,
                    flags: input.target.flags,
                    vitals: input.target.vitals,
                },
                selection: SelectionEffects {
                    recipients: input.selection.recipients,
                    critical,
                    back_multiplier: back_hit.then_some(input.selection.back_multiplier),
                    repeat: input.selection.repeat,
                },
            },
            random,
        )
        .map_err(|failure| ResolutionFailure::Formula(failure.formula))?;
        (amount, shielded) = calculated;
        if formula_active {
            if let Some(effect) = input.additional {
                effect.scale_amount(
                    &mut amount,
                    &input.source,
                    &input.target,
                    input.additional_context,
                );
            }
        }
    }
    Ok(apply::finish(
        input,
        &affinities.protection,
        &definition,
        amount,
        status_roll.changes,
        resistance,
        HitDecision {
            hit,
            critical,
            physical_hit,
            requested_statuses,
            shielded,
        },
    ))
}
