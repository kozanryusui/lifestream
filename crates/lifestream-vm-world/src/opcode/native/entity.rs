//! Names native commands that mutate a selected physical actor.
//!
//! Decoding assigns these commands before execution converts their operands
//! into [`crate::host::entity::EntityCommand`] values.

/// Identifies a physical actor command in world bytecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityOpcode {
    /// Opcode 0x303 sets byte movement speed.
    SetSpeed,
    /// Opcode 0x304 sets facing and movement headings.
    SetFacing,
    /// Opcode 0x308 places the selected entity in mesh coordinates.
    SetMesh,
    /// Opcode 0x309 places the selected entity within its mesh.
    SetPosition,
    /// Opcode 0x30a sets vertical render-offset change per step.
    SetOffsetStep,
    /// Opcode 0x30b sets the vertical render offset.
    SetOffset,
    /// Opcode 0x30d restores previous physical position.
    RestorePosition,
    /// Opcode 0x30e selects a forced animation and repeat behavior.
    SetAnimation,
    /// Opcode 0x321 faces an environmental zone.
    FaceZone,
    /// Opcode 0x328 sets movement direction independently of facing.
    MoveDirection,
    /// Opcode 0x336 sets byte movement speed with a multiplier of sixteen.
    SetSpeed16,
    /// Opcode 0x338 clears the selected entity's hidden flag.
    Show,
    /// Opcode 0x339 sets the selected entity's hidden flag.
    Hide,
    /// Opcode 0x33a sets altitude change per movement step.
    SetAltitudeStep,
    /// Opcode 0x34f sets the selected entity's altitude.
    SetAltitude,
}

impl EntityOpcode {}
