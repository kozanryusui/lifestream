//! Decodes calculation selectors into accuracy, statistic and amount rules.
//!
//! Kernel, scene and weapon records use these selectors. Decoding applies
//! extended-formula and weapon-modifier selection before gameplay consumes the
//! definition. Empty and absent formulas retain distinct behavior.

/// Chooses the actor statistic and recipient defense used by an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatLane {
    /// Uses physical attack and defense.
    Physical,
    /// Uses magical attack and defense.
    Magical,
}

/// Chooses the accuracy sequence preceding amount calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accuracy {
    /// Runs no accuracy or critical operation.
    Unconditional,
    /// Runs physical accuracy and then critical chance.
    Physical,
    /// Runs physical accuracy without a critical roll.
    PhysicalWithoutCritical,
    /// Runs magical accuracy.
    Magical,
    /// Requires the recipient level to be divisible by the action accuracy value.
    LevelDivisibility,
    /// Checks control eligibility and rolls manipulation chance.
    Manipulate,
}

/// Chooses an amount or elemental outcome calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formula {
    /// Formula 0 suppresses a numeric result.
    NoNumber,
    /// Formula 1 computes physical damage.
    Physical,
    /// Formula 2 computes magical damage.
    Magical,
    /// Formula 3 scales the recipient's current selected resource by power/32.
    CurrentResource,
    /// Formula 4 scales the recipient's maximum selected resource by power/32.
    MaximumResource,
    /// Formula 5 computes recovery from magic, level and power.
    Recovery,
    /// Formula 6 supplies twenty resource points per power unit.
    Item,
    /// Formula 7 scales power by recipient defense and applies variance.
    DefenseScaled,
    /// Formula 8 selects Death or full restoration from the elemental response.
    DeathOrRestoration,
    /// Formula 9 doubles the acting attack statistic before physical calculation.
    Throw,
    /// Formula 10 divides power across the selected recipients, rounding upward.
    DividedPower,
    /// Formula 16 supplies the acting actor's current HP.
    ActingHp,
    /// Formula 17 supplies the acting actor's missing HP.
    MissingHp,
    /// Formula 24 multiplies rolled dice by their largest matching group.
    Dice,
    /// Formula 25 supplies the persistent escape/outcome count.
    Escapes,
    /// Formula 26 supplies the recipient's current HP minus a point.
    HpMinusOne,
    /// Formula 27 encodes elapsed hours and remaining minutes as an amount.
    PlayTime,
    /// Formula 28 supplies ten points per saved recipient kill.
    KillCount,
    /// Formula 29 supplies 1111 points per occupied recipient materia position.
    MateriaCount,
    /// Empty formulas 18 through 23 run surrounding additional-effect phases.
    Empty {
        /// Formula index from the definition, constrained to 18 through 23.
        index: u8,
    },
    /// Absent formulas skip amount calculation and its surrounding additional-effect phases.
    Absent {
        /// Formula index from the definition, in 11 through 15 or 30 through 31.
        index: u8,
    },
}

impl Formula {
    /// Decodes an effective formula index after category selection.
    pub(super) fn from_index(index: u8) -> Self {
        match index {
            0 => Self::NoNumber,
            1 => Self::Physical,
            2 => Self::Magical,
            3 => Self::CurrentResource,
            4 => Self::MaximumResource,
            5 => Self::Recovery,
            6 => Self::Item,
            7 => Self::DefenseScaled,
            8 => Self::DeathOrRestoration,
            9 => Self::Throw,
            10 => Self::DividedPower,
            16 => Self::ActingHp,
            17 => Self::MissingHp,
            18..=23 => Self::Empty { index },
            24 => Self::Dice,
            25 => Self::Escapes,
            26 => Self::HpMinusOne,
            27 => Self::PlayTime,
            28 => Self::KillCount,
            29 => Self::MateriaCount,
            _ => Self::Absent { index },
        }
    }
}

/// Retains the rules selected by a calculation byte.
#[derive(Clone, Debug)]
pub struct Calculation {
    /// Definition-selected statistic and defense lane.
    pub lane: StatLane,
    /// Definition-selected hit operations, performed before the formula.
    pub accuracy: Accuracy,
    /// Effective amount rule after category selection.
    pub formula: Formula,
    /// Weapon modifier index from calculations a0 through af; [`ActionDefinition::additional`](super::ActionDefinition::additional) holds its effect.
    pub(crate) weapon_modifier: Option<u8>,
}

impl Calculation {
    /// Decodes statistic selection, accuracy and extended formula categories.
    pub fn from_raw(raw: u8) -> Self {
        let category = raw >> 4;
        let low = raw & 0x0f;
        let lane = match category {
            0 | 1 | 3 | 6 | 10 | 11 => StatLane::Physical,
            _ => StatLane::Magical,
        };
        let accuracy = match category {
            1 | 6 | 10 => Accuracy::Physical,
            2 | 7 => Accuracy::Magical,
            8 => Accuracy::LevelDivisibility,
            9 => Accuracy::Manipulate,
            11 => Accuracy::PhysicalWithoutCritical,
            _ => Accuracy::Unconditional,
        };
        let formula = match category {
            6 | 7 => Formula::from_index(low | 0x10),
            10 => Formula::Physical,
            _ => Formula::from_index(low),
        };
        Self {
            lane,
            accuracy,
            formula,
            weapon_modifier: (category == 10).then_some(low),
        }
    }
}
