//! Names native commands that wait for host or actor state.
//!
//! Execution polls these commands and rewinds the owning script while their
//! condition remains pending.

/// Identifies a native wait condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOpcode {
    /// Opcode 0x327 waits for a choice result.
    Choice,
    /// Opcode 0x32d requests dialog close and waits for completion.
    CloseMessage,
    /// Opcode 0x32e waits for the dialog to become idle.
    Message,
    /// Opcode 0x334 waits for the last requested model's priority to clear.
    Script,
    /// Opcode 0x341 waits for the chocobo sequence to become ready.
    Chocobo,
    /// Opcode 0x342 waits for chocobo actors to finish.
    ChocoboActors,
}
