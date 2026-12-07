//! Compatibility-quirk commands emitted by the field VM.
//!
//! These commands represent hardcoded field-runtime behavior that scripts
//! trigger through ordinary VM state. The VM detects the script-visible state
//! transition and leaves frame-by-frame effect simulation to the host.

/// A compatibility-quirk command produced by script-visible VM state changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuirkCommand {
    /// Sets the target enabled state for the field rain-line particle effect.
    ///
    /// Produced when script-visible bank 5 address `0x83` bit `7` changes.
    /// The host owns the per-frame intensity ramp and particle records.
    SetRainLinesEnabled {
        /// Target enabled state read from bank 5 address `0x83` bit `7`.
        enabled: bool,
    },
}
