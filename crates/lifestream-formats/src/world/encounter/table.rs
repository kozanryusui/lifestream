//! Parses world encounter groups while retaining zero-weight slots.
//!
//! Group order is significant to selection. Runtime probability and terrain
//! routing are not applied while reading the resource.

use super::formation::PackedWorldFormation;

use binrw::{BinRead, BinWrite};

/// Supplies the encounter groups for an area's terrain slot.
#[derive(BinRead, BinWrite, Clone, Debug, PartialEq, Eq)]
pub struct WorldEncounterTable {
    /// Enable byte; bit 0 enables encounters, bits 1 to 7 are reserved and 0 in stock data.
    pub flags: u8,
    /// Encounter-meter divisor; zero invokes the runtime's saturation rule.
    pub rate_divisor: u8,
    /// Ordinary formation slots, including zero-weight entries.
    pub normal: [PackedWorldFormation; 6],
    /// Alternative pair considered before the party-dependent formation.
    pub alternate_pair: [PackedWorldFormation; 2],
    /// Alternative formation requiring at least two party members.
    pub multiple_party: PackedWorldFormation,
    /// Alternative formation considered after the party-dependent slot.
    pub alternate_single: PackedWorldFormation,
    /// Chocobo formation slots, including zero-weight entries.
    pub chocobo: [PackedWorldFormation; 4],
    /// Final resource word not consumed by the encounter selector.
    pub unused: u16,
}

impl WorldEncounterTable {
    /// Decodes the table's enable bit without treating reserved bits as enablement.
    pub fn enabled(&self) -> bool {
        self.flags & 1 != 0
    }

    /// Extracts unclassified enable-word bits without shifting their positions.
    pub fn unknown_flags(&self) -> u8 {
        self.flags & !1
    }
}
