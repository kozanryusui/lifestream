//! Character statistics and semantic changes to them live here.
//!
//! Binary parsers resolve encoded identifiers and amounts into these values.
//! The resulting changes contain no sentinels, table positions, or fractional
//! ratios.

use serde::{Deserialize, Serialize};

/// Identifies a character statistic affected by equipment or materia.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Stat {
    /// Strength controls physical attack power.
    Strength,
    /// Vitality controls physical defense.
    Vitality,
    /// Magic controls magical attack power.
    Magic,
    /// Spirit controls magical defense.
    Spirit,
    /// Dexterity controls speed and related combat calculations.
    Dexterity,
    /// Luck controls critical hits and related combat calculations.
    Luck,
    /// Attack is the derived physical attack value.
    Attack,
    /// Defense is the derived physical defense value.
    Defense,
    /// Maximum HP is the character's HP capacity.
    MaxHp,
    /// Maximum MP is the character's MP capacity.
    MaxMp,
}

impl Stat {
    /// Converts a kernel statistic identifier into a semantic statistic.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Strength),
            1 => Some(Self::Vitality),
            2 => Some(Self::Magic),
            3 => Some(Self::Spirit),
            4 => Some(Self::Dexterity),
            5 => Some(Self::Luck),
            6 => Some(Self::Attack),
            7 => Some(Self::Defense),
            8 => Some(Self::MaxHp),
            9 => Some(Self::MaxMp),
            _ => None,
        }
    }
}

/// Describes a signed change to a character statistic.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StatChange {
    /// Changes a statistic by a signed value in that statistic's units.
    Value {
        /// Statistic affected by the change.
        stat: Stat,
        /// Signed change in the statistic's units.
        amount: i16,
    },
    /// Changes a statistic by signed integer percentage points.
    Percentage {
        /// Statistic affected by the change.
        stat: Stat,
        /// Signed change in percentage points.
        percentage: i16,
    },
}
