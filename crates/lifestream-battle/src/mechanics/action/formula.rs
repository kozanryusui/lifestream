//! Calculates integer battle amounts before elemental outcomes and resource application.
//!
//! Hit resolution supplies actor snapshots, critical decisions and selected-target
//! counts. Calculation consumes variance draws even when accuracy has failed.
//! Final hit handling owns caps, immunity, absorption and live resource mutation.
//! Resolution supplies game-clock and recipient loadout values for persistent
//! formulas; amount calculation leaves those sources unchanged.

use crate::combatant::{
    state::{ActorFlags, CombatStats, Vitals},
    status::StatusSet,
};

use lifestream_formats::battle::action::{
    ActionDefinition, Formula, Modifier, StatLane, TargetDefinition, TargetScope,
};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};
use std::num::NonZeroUsize;

/// Borrows an actor's formula inputs for the current ordered hit.
pub(super) struct FormulaActor<'a> {
    /// Effective actor statistics in points, including temporary percentage modifiers.
    pub stats: &'a CombatStats,
    /// Status snapshot used by this hit's amount modifiers.
    pub statuses: &'a StatusSet,
    /// Actor flags supplying row and defending state.
    pub flags: &'a ActorFlags,
    /// Current and maximum HP/MP in points, read before this hit applies changes.
    pub vitals: &'a Vitals,
}

/// Retains selection and hit decisions used by amount calculation.
pub(super) struct SelectionEffects {
    /// Nonempty selected group count used by selection penalties.
    pub recipients: NonZeroUsize,
    /// Successful critical decision applied by the physical formula.
    pub critical: bool,
    /// Directional damage multiplier in eighths; absent for an ordinary facing hit.
    pub back_multiplier: Option<u8>,
    /// Group repeat of a Quadra Magic cast; halves the amount and the resource formulas.
    pub repeat: bool,
}

/// Borrows definition, actor and selection inputs for amount calculation.
pub(super) struct DamageInput<'a> {
    /// Invocation definition supplying formula, power, elements and modifiers.
    pub definition: &'a ActionDefinition,
    /// Acting actor values latched for this hit.
    pub source: FormulaActor<'a>,
    /// Recipient values before this hit applies changes.
    pub target: FormulaActor<'a>,
    /// Selection and hit decisions owned by resolution.
    pub selection: SelectionEffects,
    /// Resolution-owned persistent values latched before this hit changes resources.
    pub persistent: &'a PersistentAmounts,
    /// Hit-owned effective power before formula calculation, in formula units, below 214000.
    pub power: u32,
    /// Thrown weapon attack plus the thrower's Strength, in points; zero outside Throw.
    pub thrown: u32,
    /// Percentage added to the amount after Barrier, from linked MP Turbo.
    pub bonus: u32,
}

/// Supplies persistent clock and recipient loadout inputs for extended formulas.
pub(super) struct PersistentAmounts {
    /// Saved completed escape/removal count from zero through 65535, latched before this hit.
    pub escapes: u16,
    /// Game-memory elapsed time in whole seconds, latched for the action's hit group.
    pub elapsed_seconds: u32,
    /// Recipient's preparation-time saved enemy kill count; zero for enemy recipients.
    pub recipient_kills: u16,
    /// Recipient's occupied weapon/armor materia positions, bounded to16; zero for enemies.
    pub recipient_materia: u8,
}

/// Selects the amount or elemental operation produced by a formula.
#[derive(Debug)]
pub(super) enum FormulaAmount {
    /// Supplies resource points before elemental modifiers and the final cap.
    Number(
        /// Nonnegative HP or MP points computed by the selected formula.
        u32,
    ),
    /// Suppresses the numeric result for zero-power or no-number formulas.
    NoNumber,
    /// Requests elemental Death or full restoration based on the response.
    DeathOrRestoration,
}

/// Reports a formula requiring mechanics beyond the basic resolver.
#[derive(Debug)]
pub(super) struct FormulaFailure {
    /// Definition-selected formula that lacks its required contextual inputs.
    pub formula: Formula,
}

/// Applies group selection or repeat, recipient [`StatusEffect::Barrier`] or [`StatusEffect::MagicBarrier`], and the percentage bonus.
///
/// Sets `shielded` when the barrier halves the amount.
fn selection_and_barrier(mut amount: i64, input: &DamageInput<'_>, shielded: &mut bool) -> i64 {
    let bypass = match &input.definition.targets {
        TargetDefinition::Selection(selection) => {
            (matches!(
                input.definition.damage.calculation.formula,
                Formula::Magical
            ) && matches!(selection.scope, TargetScope::Group)
                && !selection.toggle_scope)
                || selection.random
        }
        _ => false,
    };
    // A group repeat always halves; otherwise several recipients take two thirds.
    if input.selection.repeat {
        amount >>= 1;
    } else if input.selection.recipients.get() > 1 && !bypass {
        amount = amount * 2 / 3;
    }
    let barrier = match input.definition.damage.calculation.lane {
        StatLane::Physical => StatusEffect::Barrier,
        StatLane::Magical => StatusEffect::MagicBarrier,
    };
    if input.target.statuses.contains(&barrier) {
        amount /= 2;
        *shielded = true;
    }
    // A percentage bonus adds trunc(amount * bonus / 100) after Barrier.
    amount + amount * i64::from(input.bonus) / 100
}

/// Applies the 0x0f01-through-0x1000 variance factor and minimum amount.
fn variance(amount: i64, random: &mut SmallRng) -> i64 {
    // Native factor is (random byte + 0x0f01) / 0x1000, followed by a one-point minimum.
    ((amount * (i64::from(random.random::<u8>()) + 0x0f01)) >> 12).max(1)
}

/// Computes physical, magical, percentage and item amounts using integer rounding.
///
/// The flag reports whether [`StatusEffect::Barrier`] or [`StatusEffect::MagicBarrier`] halved the amount.
pub(super) fn calculate(
    input: &DamageInput<'_>,
    random: &mut SmallRng,
) -> Result<(FormulaAmount, bool), FormulaFailure> {
    let damage = &input.definition.damage;
    if damage.power == 0 || matches!(damage.calculation.formula, Formula::NoNumber) {
        return Ok((FormulaAmount::NoNumber, false));
    }
    let mut shielded = false;
    let physical = matches!(damage.calculation.lane, StatLane::Physical);
    let attack = if matches!(damage.calculation.formula, Formula::Throw) {
        // Formula 9 replaces the attack statistic with twice the thrown attack.
        i64::from(input.thrown) * 2
    } else {
        i64::from(if physical {
            input.source.stats.attack
        } else {
            input.source.stats.magic
        })
    };
    let defense = if damage.modifiers.contains(&Modifier::IgnoreDefense) {
        0
    } else {
        i64::from(if physical {
            input.target.stats.defense
        } else {
            input.target.stats.magic_defense
        })
        .min(512)
    };
    let level = i64::from(input.source.stats.level);
    let power = i64::from(input.power);
    let mp = damage.modifiers.contains(&Modifier::MPDamage);
    let amount = match &damage.calculation.formula {
        Formula::Physical | Formula::Throw => {
            // Native divisions L*A/32 and (L+A)/32 precede multiplication by defense and power.
            let mut amount = ((level * attack / 32 * ((level + attack) / 32) + attack)
                * (512 - defense)
                * power)
                / 8192;
            if input.selection.critical || damage.modifiers.contains(&Modifier::AlwaysCriticalHit) {
                amount *= 2;
            }
            if input.source.statuses.contains(&StatusEffect::Berserk) {
                amount = (amount * 3) >> 1;
            }
            let short = matches!(&input.definition.targets, TargetDefinition::Selection(selection) if selection.short_range);
            if short && (input.source.flags.back_row || input.target.flags.back_row) {
                amount /= 2;
            }
            if input.target.flags.defending {
                amount /= 2;
            }
            if let Some(multiplier) = input.selection.back_multiplier {
                amount = (amount * i64::from(multiplier)) >> 3;
            }
            if input.source.statuses.contains(&StatusEffect::Frog) {
                amount >>= 2;
            }
            if input.target.statuses.contains(&StatusEffect::Sadness) {
                amount -= amount * 3 / 10;
            }
            amount = selection_and_barrier(amount, input, &mut shielded);
            if input.source.statuses.contains(&StatusEffect::Small) {
                amount = 0;
            }
            variance(amount, random)
        }
        Formula::Magical => {
            let mut amount = 6 * (attack + level) * (512 - defense) * power / 8192;
            if input.target.statuses.contains(&StatusEffect::Sadness) {
                amount -= amount * 3 / 10;
            }
            variance(selection_and_barrier(amount, input, &mut shielded), random)
        }
        Formula::Recovery => variance(
            selection_and_barrier(6 * (attack + level) + 22 * power, input, &mut shielded),
            random,
        ),
        Formula::Item => 20 * power,
        Formula::DefenseScaled => variance(power * (512 - defense) / 32, random),
        Formula::CurrentResource | Formula::MaximumResource => {
            let resource = match (&damage.calculation.formula, mp) {
                (Formula::CurrentResource, false) => input.target.vitals.hp,
                (Formula::CurrentResource, true) => u32::from(input.target.vitals.mp),
                (_, false) => input.target.vitals.hp_max,
                (_, true) => u32::from(input.target.vitals.mp_max),
            };
            // A group repeat divides by 64 instead of 32; both operands are nonnegative.
            i64::from(resource) * power / if input.selection.repeat { 64 } else { 32 }
        }
        Formula::DeathOrRestoration => return Ok((FormulaAmount::DeathOrRestoration, false)),
        Formula::ActingHp => i64::from(input.source.vitals.hp),
        Formula::MissingHp => i64::from(
            input
                .source
                .vitals
                .hp_max
                .saturating_sub(input.source.vitals.hp),
        ),
        Formula::HpMinusOne => i64::from(input.target.vitals.hp.saturating_sub(1)),
        Formula::PlayTime => {
            let minutes = i64::from(input.persistent.elapsed_seconds / 60);
            100 * (minutes / 60) + minutes % 60
        }
        Formula::KillCount => i64::from(input.persistent.recipient_kills) * 10,
        Formula::Escapes => i64::from(input.persistent.escapes),
        Formula::MateriaCount => i64::from(input.persistent.recipient_materia) * 1111,
        // Preparation rolls the dice and supplies their amount as power.
        Formula::Dice => power,
        Formula::DividedPower => {
            let count = input.selection.recipients.get() as u128;
            u128::from(input.power).div_ceil(count) as i64
        }
        Formula::Empty { .. } | Formula::Absent { .. } => 0,
        Formula::NoNumber => return Ok((FormulaAmount::NoNumber, false)),
    };
    Ok((
        FormulaAmount::Number(amount.clamp(0, i64::from(u32::MAX)) as u32),
        shielded,
    ))
}
