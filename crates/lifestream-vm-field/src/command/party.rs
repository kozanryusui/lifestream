//! Party-domain commands.

use crate::opcode::PartySlot;

/// A party command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyCommand {
    /// Active party composition changed in savemap.
    PartyChanged,
    /// Apply HP/MP max to current party, do not cure status ailments.
    SetHpMaxParty,
    /// Apply HP/MP so all characters and cure status ailments.
    FullHealAll,
    /// Increase MP values.
    IncreaseMp { party: PartySlot, value: u16 },
    /// Decrease MP values.
    DecreaseMp { party: PartySlot, value: u16 },
    /// Increase HP values.
    IncreaseHp { party: PartySlot, value: u16 },
    /// Decrease HP values.
    DecreaseHp { party: PartySlot, value: u16 },
}
