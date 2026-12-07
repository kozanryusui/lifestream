//! Names native commands that change camera or environmental presentation.
//!
//! Decoding assigns these commands before execution converts their operands
//! into [`crate::host::presentation::PresentationCommand`] values.

/// Identifies a camera or environmental command in world bytecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentOpcode {
    /// Opcode 0x310 selects an environmental zone and its kind.
    SelectZone,
    /// Opcode 0x311 sets the selected zone's mesh coordinates.
    ZoneMesh,
    /// Opcode 0x312 sets the selected zone's coordinates within its mesh.
    ZonePosition,
    /// Opcode 0x313 sets the selected zone's lighting color.
    ZoneLight,
    /// Opcode 0x314 sets the selected zone's influence radii.
    ZoneRadii,
    /// Opcode 0x315 sets the selected zone's upper sky color.
    ZoneSky1,
    /// Opcode 0x316 sets the selected zone's lower sky color.
    ZoneSky2,
    /// Opcode 0x319 sets camera and minimap modes.
    CameraModes,
    /// Opcode 0x31c sets camera automation.
    CameraAutomation,
    /// Opcode 0x31e sets target camera yaw.
    CameraYaw,
    /// Opcode 0x31f sets camera yaw change per tick.
    CameraYawSpeed,
    /// Opcode 0x329 sets camera tilt change per tick.
    CameraTiltSpeed,
    /// Opcode 0x32a sets camera distance change per tick.
    CameraDistanceSpeed,
    /// Opcode 0x32f sets current and target camera yaw.
    CameraSnap,
    /// Opcode 0x349 sets the terrain replacement stage.
    TerrainReplacement,
    /// Opcode 0x34b sets the chocobo palette selector.
    ChocoboColor,
    /// Opcode 0x34c sets the submarine palette selector.
    SubmarineColor,
    /// Opcode 0x350 sets the meteor environment state.
    EnvironmentState,
    /// Opcode 0x352 sets camera shake.
    Shake,
}

impl EnvironmentOpcode {}
