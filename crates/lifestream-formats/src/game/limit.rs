//! Limit level and attack-position identities live here.
//!
//! Character records own learned flags and the selected level. Kernel character
//! definitions assign attacks to the three positions within each level.

/// Identifies a selectable Limit level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitLevel {
    /// First Limit level.
    First,
    /// Second Limit level.
    Second,
    /// Third Limit level.
    Third,
    /// Fourth Limit level.
    Fourth,
}

impl LimitLevel {
    /// Lists levels in menu order.
    pub const ALL: [Self; 4] = [Self::First, Self::Second, Self::Third, Self::Fourth];

    /// Returns the zero-based level index used by kernel tables.
    pub fn index(&self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
            Self::Third => 2,
            Self::Fourth => 3,
        }
    }

    /// Decodes a selected level in the persisted range `1..=4`.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::First),
            2 => Some(Self::Second),
            3 => Some(Self::Third),
            4 => Some(Self::Fourth),
            _ => None,
        }
    }
}

/// Identifies an attack position within a Limit level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitAttackSlot {
    /// First attack position.
    First,
    /// Second attack position.
    Second,
    /// Third attack position, unused by the original character definitions.
    Third,
}

impl LimitAttackSlot {
    /// Lists attack positions in menu order.
    pub const ALL: [Self; 3] = [Self::First, Self::Second, Self::Third];

    /// Returns the zero-based attack position within a level.
    pub fn index(&self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
            Self::Third => 2,
        }
    }
}
