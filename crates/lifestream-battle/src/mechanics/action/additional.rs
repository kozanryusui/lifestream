//! Defines additional effects applied during ordered hit resolution.
//!
//! Resolution decodes supported selectors before hit work starts. Calculation
//! applies power changes after accuracy and amount multipliers after the formula.
//! Resolution commits statistic changes after successful hit eligibility.
//! Action completion projects party revival and Limit filling after target hits.
//! Other selectors retain an explicit resolution failure until their owner exists.

use super::{formula::FormulaAmount, hit::HitActor, result::ResolutionFailure};
use crate::combatant::{modifiers::StatChange, party::PartyMember, state::Vitals};
use lifestream_app::resource::ItemCatalog;

use lifestream_formats::{
    battle::action::{ActionDefinition, AdditionalEffect},
    MateriaInstance, StatusEffect,
};

/// Supplies party, selected-enemy and source-loadout amounts for the current hit.
#[derive(Default)]
pub(super) struct HitContext {
    /// Resolution-owned number of dead present party actors, bounded to three.
    pub dead_party: u8,
    /// Selected enemy actors' average level in integer level units; zero for no enemies.
    pub enemy_level: u8,
    /// Acting live gauge times selected Limit level, in gauge units, bounded to 1020.
    pub limit_factor: u16,
    /// Acting party member's preparation-time saved kill count; zero for enemies.
    source_kills: u16,
    /// Acting weapon's capped materia AP total; eight 24-bit values bound this to 134217712.
    weapon_ap: u32,
}

/// Selects the recipients that a removal additional effect removes.
pub(super) enum RemovalScope {
    /// Selector 0x11 removes party recipients; the removal does not count as an escape.
    Party,
    /// Selector 0x12 removes any recipient as an escape.
    Any,
    /// Selector 0x1b removes enemy recipients as an escape.
    Enemies,
    /// Selector 0x23 (Remove) removes enemy recipients without Death immunity.
    Exit,
}

/// Selects the actor receiving successful-hit statistic changes.
pub(super) enum StatRecipient {
    /// Changes the acting actor for each successful recipient hit.
    Source,
    /// Changes the hit recipient.
    Target,
}

/// Selects additional mechanics applied during ordered action resolution.
pub(super) enum HitEffect {
    /// Selector 0x00 repeats target scans within the primary visual group.
    Repeat {
        /// Definition-owned scan count; zero performs the initial scan without random reduction.
        count: u8,
    },
    /// Selector 0x0e revives dead party actors after the action's target hits.
    ReviveParty,
    /// Selector 0x14 fills other party actors' Limit gauges after target hits.
    FillPartyLimit,
    /// Selector 0x19 toggles a successful party recipient's row in supported layouts.
    Row,
    /// Selectors 0x11, 0x12 and 0x1b remove a successful recipient from the battle.
    ///
    /// A removed enemy grants no rewards and takes no further reactions. A removed
    /// party member loses its statuses, readiness and queued commands.
    Remove {
        /// Recipients that the selector removes.
        scope: RemovalScope,
    },
    /// Selector 0x07 takes a random inventory item from a successful party recipient.
    ///
    /// An enemy holds at most one stolen item; its death returns the item.
    StealItem,
    /// Selector 0x06 takes 20 gil per thief level from a successful party recipient.
    ///
    /// The enemy's death returns the gil.
    StealGil,
    /// Selector 0x1a continues the command with the contained kernel attack against the
    /// living actors of the recipients' side that the action did not select.
    FollowUp {
        /// Definition parameter: kernel attack identity of the second action.
        attack: u8,
    },
    /// Selector 0x18 continues the command with the contained kernel attack against the
    /// recipients that survive the action.
    ///
    /// Enemy recipients take no counter reactions to the action.
    Pursuit {
        /// Definition parameter: kernel attack identity of the second action.
        attack: u8,
    },
    /// Selectors whose change preparation has already applied.
    ///
    /// Selector 0x02 can replace Choco/Mog with Fat Chocobo; selector 0x08 chooses
    /// Toy Box's effect variant and power; selector 0x1d lets target selection reach
    /// dead and captured actors.
    Prepared,
    /// Selector 0x01 continues Odin's summon with Gunge Lance, kernel attack 0x61, against
    /// the recipients when Steel-Bladed Sword kills none of them.
    ///
    /// Successful enemy recipients run no reaction scripts, including death scripts.
    Odin,
    /// Selector 0x10 merges the present party members into the acting member after the action.
    ///
    /// Preparation fails with text 0x50 when fewer than two members are present.
    Combine,
    /// Selector 0x03 transforms the acting party member after the action.
    Transform {
        /// Definition parameter: form 0 Galian Beast, 1 Death Gigas, 2 Hellmasker, 3 Chaos.
        form: u8,
    },
    /// Selector 0x05 ends the battle as an escape after the action.
    ///
    /// Preparation fails in formations that forbid escape.
    Escape,
    /// Selectors 0x15/0x16/0x17/0x1c add capped stat percentages after successful eligibility.
    Stats {
        /// Definition-selected actor owning the changed percentages.
        recipient: StatRecipient,
        /// Definition-selected statistic group receiving the change.
        change: StatChange,
        /// Definition parameter minus 100, in percentage points, bounded to -100 through 155.
        delta: i16,
    },
    /// Selector 0x04 clears rolled criticals and selects directional damage from recipient facing.
    Facing {
        /// Definition-supplied facing comparison; only zero and one can match the actor bit.
        parameter: u8,
    },
    /// Selector 0x09 multiplies the amount by eight when actor levels match.
    EqualLevel,
    /// Selector 0x0a multiplies the amount by the acting actor's weighted status count.
    StatusCount,
    /// Selector 0x0b scales the amount for low HP and Death Sentence.
    DeathSentence,
    /// Selector 0x0c multiplies the amount by one plus the dead party count.
    DeadParty,
    /// Selector 0x0d replaces power with the selected enemies' average level.
    EnemyLevel,
    /// Selector 0x1e scales power by the acting actor's current/maximum HP ratio.
    HpPower,
    /// Selector 0x1f scales power by the acting actor's current/maximum MP ratio.
    MpPower,
    /// Selector 0x20 scales power by the acting weapon's capped materia AP.
    ApPower,
    /// Selector 0x21 scales power by the acting member's saved kill count.
    KillPower,
    /// Selector 0x22 scales power by the acting gauge and selected Limit level.
    LimitPower,
}

impl HitEffect {
    /// Resolves the definition's additional effect before hit randomness changes.
    pub fn load(definition: &ActionDefinition) -> Result<Option<Self>, ResolutionFailure> {
        let stats = |recipient, change, percent: &u8| Self::Stats {
            recipient,
            change,
            delta: i16::from(*percent) - 100,
        };
        Ok(Some(match &definition.additional {
            None => return Ok(None),
            Some(AdditionalEffect::Repeat { count }) => Self::Repeat { count: *count },
            Some(AdditionalEffect::Facing { facing }) => Self::Facing { parameter: *facing },
            Some(AdditionalEffect::Row) => Self::Row,
            Some(AdditionalEffect::RemoveParty) => Self::Remove {
                scope: RemovalScope::Party,
            },
            Some(AdditionalEffect::RemoveAny) => Self::Remove {
                scope: RemovalScope::Any,
            },
            Some(AdditionalEffect::RemoveEnemies) => Self::Remove {
                scope: RemovalScope::Enemies,
            },
            Some(AdditionalEffect::Exit) => Self::Remove {
                scope: RemovalScope::Exit,
            },
            Some(AdditionalEffect::StealItem) => Self::StealItem,
            Some(AdditionalEffect::StealGil) => Self::StealGil,
            Some(AdditionalEffect::Escape) => Self::Escape,
            Some(
                AdditionalEffect::FatChocobo { .. }
                | AdditionalEffect::ToyBox
                | AdditionalEffect::ReachCaptives,
            ) => Self::Prepared,
            Some(AdditionalEffect::Transform { form }) => Self::Transform { form: *form },
            Some(AdditionalEffect::Combine) => Self::Combine,
            Some(AdditionalEffect::OdinSword) => Self::Odin,
            Some(AdditionalEffect::FollowUp { attack }) => Self::FollowUp { attack: *attack },
            Some(AdditionalEffect::Pursuit { attack }) => Self::Pursuit { attack: *attack },
            Some(AdditionalEffect::ReviveParty) => Self::ReviveParty,
            Some(AdditionalEffect::FillPartyLimit) => Self::FillPartyLimit,
            Some(AdditionalEffect::CombatStats { percent }) => {
                stats(StatRecipient::Target, StatChange::Combat, percent)
            }
            Some(AdditionalEffect::SourceEvasion { percent }) => {
                stats(StatRecipient::Source, StatChange::Evasion, percent)
            }
            Some(AdditionalEffect::SourceAttack { percent }) => {
                stats(StatRecipient::Source, StatChange::Attack, percent)
            }
            Some(AdditionalEffect::Defenses { percent }) => {
                stats(StatRecipient::Target, StatChange::Defenses, percent)
            }
            Some(AdditionalEffect::EqualLevel) => Self::EqualLevel,
            Some(AdditionalEffect::StatusCount) => Self::StatusCount,
            Some(AdditionalEffect::DeathSentence) => Self::DeathSentence,
            Some(AdditionalEffect::DeadParty) => Self::DeadParty,
            Some(AdditionalEffect::EnemyLevel) => Self::EnemyLevel,
            Some(AdditionalEffect::HpPower) => Self::HpPower,
            Some(AdditionalEffect::MpPower) => Self::MpPower,
            Some(AdditionalEffect::ApPower) => Self::ApPower,
            Some(AdditionalEffect::KillPower) => Self::KillPower,
            Some(AdditionalEffect::LimitPower) => Self::LimitPower,
            Some(AdditionalEffect::Unknown { selector, .. }) => {
                return Err(ResolutionFailure::Additional(*selector))
            }
        }))
    }

    /// Captures source loadout amounts before ordered hits and requests catalog data only for AP power.
    pub fn context(
        &self,
        member: Option<&PartyMember>,
        catalog: Option<&ItemCatalog>,
    ) -> Result<HitContext, ResolutionFailure> {
        let mut context = HitContext::default();
        let Some(member) = member else {
            return Ok(context);
        };
        context.source_kills = member.initial.kill_count;
        if matches!(self, Self::ApPower) {
            let catalog = catalog.ok_or(ResolutionFailure::Materia)?;
            for slot in member.initial.materia_weapon.iter().flatten() {
                let definition = catalog
                    .materia(slot.instance.id())
                    .ok_or(ResolutionFailure::Materia)?;
                // Native materia words reserve eight bits for identity and twenty-four for progress.
                let cap = definition
                    .ap_thresholds
                    .last()
                    .cloned()
                    .unwrap_or(0)
                    .min(0xfffffe);
                let ap = match &slot.instance {
                    MateriaInstance::Unmastered { ap, .. } => u64::from(*ap).min(0xfffffe).min(cap),
                    MateriaInstance::Mastered { .. } => cap,
                    MateriaInstance::EnemySkill { .. } => 0,
                };
                context.weapon_ap += ap as u32;
            }
        }
        Ok(context)
    }

    /// Supplies power after accuracy and before the formula calculation.
    ///
    /// `base` is definition power in formula units. Ratio formulas require positive
    /// resource maxima with current values at most their maximum. Integer division
    /// precedes each final point. Resource ratios produce at most 766 power;
    /// the eight-slot AP total bounds all supported rules below 214000.
    pub fn power(
        &self,
        base: u8,
        resources: &Vitals,
        context: &HitContext,
    ) -> Result<u32, ResolutionFailure> {
        match self {
            Self::EnemyLevel => return Ok(u32::from(context.enemy_level)),
            Self::ApPower => return Ok((context.weapon_ap / 10000) * u32::from(base) / 16 + 1),
            Self::KillPower => {
                return Ok(u32::from(context.source_kills >> 7) * u32::from(base) / 16 + 10)
            }
            Self::LimitPower => {
                return Ok(u32::from(context.limit_factor >> 4) * u32::from(base) / 16 + 1)
            }
            _ => {}
        }
        let (current, maximum) = match self {
            Self::HpPower => (resources.hp, resources.hp_max),
            Self::MpPower => (u32::from(resources.mp), u32::from(resources.mp_max)),
            _ => return Ok(u32::from(base)),
        };
        if current > maximum {
            return Err(ResolutionFailure::ResourceMaximum);
        }
        let power = (u64::from(base) * 3 * u64::from(current))
            .checked_div(u64::from(maximum))
            .ok_or(ResolutionFailure::ResourceMaximum)?
            + 1;
        u32::try_from(power).map_err(|_| ResolutionFailure::ResourceMaximum)
    }

    /// Applies amount multipliers after formula randomness and before elemental handling.
    ///
    /// Numeric amounts use saturating arithmetic before application caps. Other
    /// formula outcomes remain unchanged. Status weights use the original masks.
    pub fn scale_amount(
        &self,
        amount: &mut FormulaAmount,
        source: &HitActor<'_>,
        target: &HitActor<'_>,
        context: &HitContext,
    ) {
        let multiplier = match self {
            Self::EqualLevel => {
                if source.stats.level == target.stats.level {
                    8
                } else {
                    1
                }
            }
            Self::StatusCount => {
                let mut statuses = *source.statuses;
                // Low HP counts as Near Death.
                if source.vitals.hp <= source.vitals.hp_max / 4 {
                    statuses.insert(&StatusEffect::NearDeath);
                }
                let count = |effects: &[StatusEffect]| {
                    effects
                        .iter()
                        .filter(|effect| statuses.contains(effect))
                        .count() as u32
                };
                // Numb and Death Sentence weigh 2 (raw masks `0x0400029a` and `0x00202000`).
                1 + count(&[
                    StatusEffect::NearDeath,
                    StatusEffect::Poison,
                    StatusEffect::Sadness,
                    StatusEffect::Silence,
                    StatusEffect::Slow,
                    StatusEffect::Darkness,
                ]) + 2 * count(&[StatusEffect::Numb, StatusEffect::DeathSentence])
            }
            Self::DeathSentence => {
                let low_hp = if source.vitals.hp <= source.vitals.hp_max / 4 {
                    2
                } else {
                    1
                };
                low_hp
                    * if source.statuses.contains(&StatusEffect::DeathSentence) {
                        4
                    } else {
                        1
                    }
            }
            Self::DeadParty => 1 + u32::from(context.dead_party),
            Self::Repeat { .. }
            | Self::ReviveParty
            | Self::FillPartyLimit
            | Self::Row
            | Self::Remove { .. }
            | Self::StealItem
            | Self::StealGil
            | Self::Escape
            | Self::Prepared
            | Self::Transform { .. }
            | Self::Combine
            | Self::Odin
            | Self::FollowUp { .. }
            | Self::Pursuit { .. }
            | Self::Stats { .. }
            | Self::Facing { .. }
            | Self::EnemyLevel
            | Self::HpPower
            | Self::MpPower
            | Self::ApPower
            | Self::KillPower
            | Self::LimitPower => 1,
        };
        if let FormulaAmount::Number(points) = amount {
            *points = points.saturating_mul(multiplier);
        }
    }
}
