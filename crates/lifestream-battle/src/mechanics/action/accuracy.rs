//! Resolves hit probability and critical chance before amount calculation.
//!
//! Resolution supplies current actor statistics and prior status/element decisions.
//! Gameplay randomness advances in operation order. Facing changes and requested
//! status removals remain the caller's responsibility. Manipulate rolls use
//! ownership checks that resolution supplies.

use crate::combatant::{
    affinities::{ResponseCategory, Responses},
    state::CombatStats,
    status::StatusSet,
};

use lifestream_formats::battle::action::{Accuracy, ActionDefinition, Modifier};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};

/// Borrows statistics and statuses used by the hit sequence.
pub(super) struct AccuracyActor<'a> {
    /// Actor-owned base statistics in points for this ordered hit.
    pub stats: &'a CombatStats,
    /// Actor-owned statuses before hit application.
    pub statuses: &'a StatusSet,
    /// Checked AI lane, with party zero through two and enemies four through nine.
    pub lane: usize,
}

/// Retains hit overrides produced before accuracy operations.
pub(super) struct AccuracyEffects {
    /// Element and status responses supplied by resistance handling.
    pub response: Responses,
    /// Status additions that passed status probability before accuracy.
    pub added: StatusSet,
    /// Directional back-hit decision made before physical accuracy.
    pub back_hit: bool,
    /// Cover interception setting physical accuracy chance to 255 before Luck.
    pub covered: bool,
    /// Acting weapon critical chance bonus in percentage points.
    pub critical_bonus: u8,
    /// Resolution-checked Manipulate eligibility for this recipient.
    pub control: ControlGate,
    /// Number of recipients in the hit's group, at least one.
    pub recipients: usize,
}

/// Retains the ownership checks that precede a Manipulate roll.
pub(super) struct ControlGate {
    /// The recipient is an enemy without a controller, the acting party actor controls
    /// no enemy, the recipient's ATB can advance and it is not immune to Manipulate.
    pub eligible: bool,
    /// The acting actor's accessory raises the chance to at least 100.
    pub boosted: bool,
}

/// Borrows definition and actor inputs for an accuracy sequence.
pub(super) struct AccuracyInput<'a> {
    /// Prepared action supplying the accuracy category and threshold.
    pub definition: &'a ActionDefinition,
    /// Acting actor's current hit inputs.
    pub source: AccuracyActor<'a>,
    /// Recipient's current hit inputs.
    pub target: AccuracyActor<'a>,
    /// Pre-accuracy overrides and acting weapon critical bonus.
    pub effects: AccuracyEffects,
}

/// Retains accuracy results until final hit eligibility and application.
pub(super) struct AccuracyResult {
    /// Accuracy success before [`StatusEffect::Reflect`], dead-target and immunity handling.
    pub hit: bool,
    /// Successful critical decision used by physical amounts and presentation.
    pub critical: bool,
    /// Recipient status removals requested by physical forced accuracy.
    pub removed: StatusSet,
}

/// Draws a percentile in the inclusive range 1 through 100.
fn percentile(random: &mut SmallRng) -> i64 {
    i64::from(random.random::<u16>()) * 99 / 65535 + 1
}

/// Draws a percentile in the inclusive range zero through 99.
fn percentage(random: &mut SmallRng) -> i64 {
    i64::from(random.random::<u8>()) * 100 / 256
}

/// Applies acting [`StatusEffect::Fury`]'s rounded thirty-percent accuracy reduction.
fn fury(chance: i64, statuses: &StatusSet) -> i64 {
    if chance < 255 && statuses.contains(&StatusEffect::Fury) {
        chance - chance * 3 / 10
    } else {
        chance
    }
}

/// Executes the definition-selected hit and critical operations in draw order.
pub(super) fn calculate(input: &AccuracyInput<'_>, random: &mut SmallRng) -> AccuracyResult {
    let damage = &input.definition.damage;
    let mut result = AccuracyResult {
        hit: true,
        critical: false,
        removed: StatusSet::default(),
    };
    match damage.calculation.accuracy {
        Accuracy::Unconditional => {}
        Accuracy::Physical | Accuracy::PhysicalWithoutCritical => {
            let mut chance = fury(
                i64::from(damage.accuracy)
                    + i64::from(input.source.stats.dexterity / 4)
                    + i64::from(input.source.stats.evasion)
                    - i64::from(input.target.stats.evasion),
                input.source.statuses,
            )
            .max(1);
            // The status branch clears Sleep, Confusion and Manipulate only when earlier overrides fail.
            if input.effects.back_hit || input.effects.response.bypasses_accuracy() {
                chance = 255;
            } else if input
                .target
                .statuses
                .intersects(&StatusSet::PHYSICAL_SURE_HIT)
            {
                chance = 255;
                result.removed = StatusSet::from_effects([
                    &StatusEffect::Sleep,
                    &StatusEffect::Confusion,
                    &StatusEffect::Manipulate,
                ]);
            } else if input.effects.covered {
                chance = 255;
            }
            let luck = percentage(random);
            if luck < i64::from(input.source.stats.luck >> 2) {
                chance = 255;
            } else if input.source.lane > 3
                && input.target.lane < 3
                && luck < i64::from(input.target.stats.luck >> 2)
            {
                chance = 0;
            }
            result.hit = percentile(random) < chance;
            if result.hit && matches!(damage.calculation.accuracy, Accuracy::Physical) {
                let chance = if input.source.statuses.contains(&StatusEffect::LuckyGirl) {
                    255
                } else {
                    (i64::from(input.source.stats.level) + i64::from(input.source.stats.luck)
                        - i64::from(input.target.stats.level))
                        / 4
                        + if input.source.lane < 3 {
                            i64::from(input.effects.critical_bonus)
                        } else {
                            0
                        }
                };
                result.critical = percentile(random) <= chance;
            }
        }
        Accuracy::Magical => {
            // Both draws precede bypass checks, preserving their effect on later gameplay rolls.
            let evasion = percentage(random);
            let threshold = percentage(random);
            if damage.accuracy < 255
                && !input.effects.response.bypasses_accuracy()
                && (!damage.modifiers.contains(&Modifier::Reflectable)
                    || !input.target.statuses.contains(&StatusEffect::Reflect))
                && (!input.effects.added.is_empty()
                    || !input.target.statuses.intersects(&StatusSet::MAGIC_SURE_HIT))
            {
                let chance = fury(i64::from(damage.accuracy), input.source.statuses);
                result.hit = evasion >= i64::from(input.target.stats.magic_evasion)
                    && chance + i64::from(input.source.stats.level)
                        - i64::from(input.target.stats.level >> 1)
                        > threshold + 1;
            }
        }
        Accuracy::LevelDivisibility => {
            result.hit =
                damage.accuracy == 0 || input.target.stats.level.is_multiple_of(damage.accuracy);
        }
        Accuracy::Manipulate => {
            result.hit = false;
            if input.effects.control.eligible
                && input.source.lane < 3
                && input.target.lane > 3
                && !input.target.statuses.contains(&StatusEffect::Manipulate)
            {
                let mut chance = (i64::from(input.source.stats.level) + 50
                    - i64::from(input.target.stats.level))
                .max(0);
                if input.effects.recipients > 1 {
                    chance = chance * 4 / 5;
                }
                if input.effects.response.contains(&ResponseCategory::SureHit) {
                    chance = 255;
                }
                if input.effects.control.boosted {
                    chance = chance.max(100);
                }
                result.hit = percentage(random) < chance;
            }
        }
    }
    result
}
