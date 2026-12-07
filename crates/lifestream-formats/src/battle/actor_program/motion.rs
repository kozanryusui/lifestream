//! Decodes actor motion instructions and their operands.
//!
//! The instruction parser supplies typed operations to the actor program compiler.
//! Runtime actor systems apply their effects and enforce resource bindings.

use binrw::BinRead;

/// Describes actor motion operations.
#[derive(BinRead, Debug, Clone)]
#[br(little)]
pub enum ActorMotion {
    /// Opcode 0xa7: Selects a motion and advances its preset starting phase.
    #[br(magic = 0xa7u8)]
    AdvancePreset {
        /// Authored selector byte interpreted by the consuming actor system.
        motion: u8,
    },
    /// Opcode 0xa9: Selects a motion and advances a phase-dependent starting frame.
    #[br(magic = 0xa9u8)]
    AdvancePhase {
        /// Skipped source byte with unknown semantics.
        reserved: u8,
        /// Authored selector byte interpreted by the consuming actor system.
        motion: u8,
    },
    /// Opcode 0xb6: Selects a motion and schedules camera gate activation.
    #[br(magic = 0xb6u8)]
    SetCameraGate {
        /// Authored selector byte interpreted by the consuming actor system.
        motion: u8,
    },
}
