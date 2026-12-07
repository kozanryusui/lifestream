//! Represents world encounter formation words without losing selection bits.

use binrw::{BinRead, BinWrite};

/// Retains the packed formation word used by weighted encounter comparisons.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedWorldFormation(
    /// Source word combining a ten-bit identity and six-bit weight.
    pub u16,
);

impl PackedWorldFormation {
    /// Decodes the battle identity while preserving the source word for selection.
    pub fn formation(&self) -> u16 {
        self.0 & 0x03ff
    }

    /// Decodes the six-bit selection weight without normalizing it.
    pub fn weight(&self) -> u8 {
        (self.0 >> 10) as u8
    }
}

/// Associates a Cloud level threshold with a Yuffie battle formation.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct YuffieEncounter {
    /// Resource threshold; sentinel values need not be valid character levels.
    pub level_threshold: u16,
    /// Formation word; [`YuffieEncounter::formation_id`] holds the formation.
    pub formation: u16,
}

impl YuffieEncounter {
    /// Returns the formation chosen when the threshold applies, the word's low ten bits.
    ///
    /// The meaning of the high six bits is not known.
    pub fn formation_id(&self) -> u16 {
        self.formation & 0x3ff
    }
}

/// Associates a chocobo battle formation with its capture rating.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChocoboEncounter {
    /// Formation matched by the encounter selector.
    pub formation: u16,
    /// Rating written to game state after selecting this formation.
    pub rating: u16,
}
