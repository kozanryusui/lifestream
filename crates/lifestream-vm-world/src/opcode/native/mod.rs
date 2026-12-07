//! Defines native world commands by the owner of their execution.
//!
//! Decoding separates host operations from VM lifecycle and wait commands.
//! Each host command family converts script operands to a typed request.

mod decode;
pub mod entity;
pub mod environment;
pub mod presentation;
pub mod table;
pub mod transition;
pub mod wait;

use entity::EntityOpcode;
use environment::EnvironmentOpcode;
use presentation::PresentationOpcode;
use transition::TransitionOpcode;
use wait::WaitOpcode;

/// Identifies a handled native command; unknown native values remain explicit no-ops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeOpcode {
    /// Mutates the selected actor through the physical host.
    Entity(EntityOpcode),
    /// Mutates camera or environmental presentation through the host.
    Environment(EnvironmentOpcode),
    /// Mutates windows, audio, fades, or effects through the host.
    Presentation(PresentationOpcode),
    /// Requests module or vehicle state through the host.
    Transition(TransitionOpcode),
    /// Polls a host or actor condition before advancing the script.
    Wait(WaitOpcode),
    /// Opcode 0x300 selects or allocates a model and requests initialization.
    SpawnModel,
    /// Opcode 0x302 selects the player entity.
    SetPlayer,
    /// Opcode 0x305 sets the executing context's byte countdown.
    SetWait,
    /// Opcode 0x306 advances a countdown and scripted movement step.
    StepWait,
    /// Opcode 0x30c requests vehicle interaction.
    VehicleInteract,
    /// Opcode 0x31a removes the selected entity.
    Remove,
    /// Opcode 0x330 selects an existing model.
    SelectModel,
    /// Opcode 0x331 requests dismount or landing.
    Dismount,
    /// Opcode 0x332 suppresses model requests and sets chocobo state 3.
    ChocoboState3,
    /// Opcode 0x333 faces another model with a heading offset.
    FaceModel,
    /// Opcode 0x335 reactivates the player's retained rider.
    RestoreRider,
    /// Opcode 0x343 detaches the selected rider and selects its replacement.
    ReplaceEntity,
    /// Opcode 0x344 saves the selected position in a point slot.
    SavePoint,
    /// Opcode 0x345 faces a saved point.
    FacePoint,
    /// Opcode 0x346 changes the selected logical model ID.
    SetModelId,
    /// Opcode 0x347 copies positions from another model.
    CopyPosition,
    /// Opcode 0x353 restores the controlled actor's remembered return position.
    ReturnPosition,
    /// Opcode 0x354 sets model/global event-request permission.
    ScriptEnabled,
}
