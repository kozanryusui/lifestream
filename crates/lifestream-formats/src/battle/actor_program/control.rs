//! Decodes actor control instructions and their operands.
//!
//! The instruction parser supplies typed operations to the actor program compiler.
//! Runtime actor systems apply their effects and enforce resource bindings.

use binrw::BinRead;

/// Describes actor control operations.
#[derive(BinRead, Debug, Clone)]
#[br(little)]
pub enum ActorControl {
    /// Opcode 0x9e: Waits for action effects and actor readiness.
    #[br(magic = 0x9eu8)]
    WaitEffects,
    /// Opcode 0xa2: Replaces the party model with the one that opcode 0xac selected and
    /// continues in the new model's stream.
    #[br(magic = 0xa2u8)]
    ReplacePartyModel {
        /// Stream of the new model that execution continues in.
        selector: u8,
    },
    /// Opcode 0xaa: Clears the camera-script gate.
    #[br(magic = 0xaau8)]
    ReleaseCameraGate,
    /// Opcode 0xb2: Marks the destination of a status-dependent byte scan.
    #[br(magic = 0xb2u8)]
    StatusMarker,
    /// Opcode 0xb3: Scans through the next status marker when status mask 0x1000 is set.
    #[br(magic = 0xb3u8)]
    SkipStatusBranch,
    /// Opcode 0xc1: Restarts a raw-byte scan through the first loop marker.
    #[br(magic = 0xc1u8)]
    LoopMarker,
    /// Opcode 0xc5: Loads the wait counter from its configured duration.
    #[br(magic = 0xc5u8)]
    WaitPreset,
    /// Opcode 0xc6: Sets the configured wait duration.
    #[br(magic = 0xc6u8)]
    SetWaitPreset {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xc7: Starts a stream on another eligible enemy actor.
    #[br(magic = 0xc7u8)]
    StartChild {
        /// Signed actor-slot displacement relative to the executing actor.
        actor_delta: i16,
        /// Authored selector byte interpreted by the consuming actor system.
        stream: u8,
    },
    /// Opcode 0xc9: Marks the destination of loop and preparation-retry scans.
    #[br(magic = 0xc9u8)]
    LoopAnchor,
    /// Opcode 0xca: Scans through the first loop marker while preparation is busy.
    #[br(magic = 0xcau8)]
    RetryPreparation,
    /// Opcode 0xce: Scans through raw byte 0xcd for enemy actors.
    #[br(magic = 0xceu8)]
    SkipEnemyBranch,
    /// Opcode 0xd6: Schedules action effect startup after a delay and preparation completion.
    #[br(magic = 0xd6u8)]
    StartEffectAfterDelay {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
    },
    /// Opcode 0xda: Replaces the attack effect and selects the magic command.
    #[br(magic = 0xdau8)]
    ReplaceEffect {
        /// Authored selector byte interpreted by the consuming actor system.
        effect: u8,
    },
    /// Opcode 0xe8: Starts preparation for the actor's command and effect.
    #[br(magic = 0xe8u8)]
    PrepareEffect,
    /// Opcode 0xeb: Starts the command family's alternate effect when preparation is ready.
    #[br(magic = 0xebu8)]
    StartAlternateEffect,
    /// Opcode 0xec: Starts the action effect when preparation is ready.
    #[br(magic = 0xecu8)]
    StartEffect,
    /// Opcode 0xee: Restores the saved idle stream and marks the actor ready.
    #[br(magic = 0xeeu8)]
    ReturnIdle,
    /// Opcode 0xf1: Marks the actor ready and retains this instruction and pose.
    #[br(magic = 0xf1u8)]
    Hold,
    /// Opcode 0xf2: Consumes an empty instruction.
    #[br(magic = 0xf2u8)]
    Noop,
    /// Opcode 0xf3: Decrements the wait counter and holds while it remains nonzero.
    #[br(magic = 0xf3u8)]
    Wait,
    /// Opcode 0xf4: Loads the current wait counter.
    #[br(magic = 0xf4u8)]
    SetWait {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xf5: Selects another enemy model and requests stream initialization.
    #[br(magic = 0xf5u8)]
    ChangeEnemyModel {
        /// Authored selector byte interpreted by the consuming actor system.
        selector: u8,
    },
    /// Opcode 0xf8: Starts an indexed render substream from the current actor member.
    #[br(magic = 0xf8u8)]
    StartRenderStream {
        /// Authored selector byte interpreted by the consuming actor system.
        stream: u8,
    },
    /// Opcode 0xfe: Restarts the saved stream when wait is zero and the next byte is 0xc0.
    #[br(magic = 0xfeu8)]
    RestartIfToken,
    /// Opcode 0xff: Restores the saved idle stream and marks the actor ready.
    #[br(magic = 0xffu8)]
    ReturnIdleAlternate,
}
