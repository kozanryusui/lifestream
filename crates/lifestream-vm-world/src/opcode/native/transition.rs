//! Names native commands that request module or vehicle state changes.
//!
//! Decoding assigns these commands before execution converts their operands
//! into [`crate::host::transition::TransitionCommand`] values.

/// Identifies a module or vehicle command in world bytecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOpcode {
    /// Opcode 0x307 sets the script-owned player-control gate.
    SetControl,
    /// Opcode 0x317 requests a battle.
    Battle,
    /// Opcode 0x318 requests a field and entrance.
    Field,
    /// Opcode 0x320 enables the Midgar Zolom.
    EnableZolom,
    /// Opcode 0x32b sets random-encounter permission.
    RandomEncounters,
    /// Opcode 0x337 sets Tiny Bronco flight permission.
    TinyBroncoFlight,
    /// Opcode 0x33c requests surfacing.
    SpecialTransition,
    /// Opcode 0x33d requests world reinitialization.
    FieldState8,
    /// Opcode 0x33f requests chocobo route construction.
    ChocoboRoute,
    /// Opcode 0x340 sets chocobo encounter behavior.
    ChocoboChoice,
    /// Opcode 0x355 sets outgoing battle timer seconds.
    BattleTimer,
}

impl TransitionOpcode {}
