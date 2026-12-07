//! Movement-domain commands.

use crate::command::common::FieldRotation;

use crate::command::entity::{InterpolationCurve, LadderKey, MoveTarget, MovementSpeed};
use crate::entity::EntityIndex;
use crate::opcode::OffsetMovementType;
use lifestream_types::FrameDuration;

/// A movement command for the host.
#[derive(Debug, Clone, PartialEq)]
pub enum MovementCommand {
    /// Places an entity in field units.
    ///
    /// A `None` Z or walkmesh triangle keeps the entity's value. Reads through
    /// [`FieldHost::entity_position`](crate::FieldHost::entity_position) see
    /// the placement at once.
    SetEntityPosition {
        entity: EntityIndex,
        x: i16,
        y: i16,
        z: Option<i16>,
        walkmesh: Option<u16>,
    },
    /// Set entity facing direction.
    SetEntityDirection {
        entity: EntityIndex,
        direction: FieldRotation,
    },
    /// Move an entity toward a movement target.
    ///
    /// All movement opcodes use full walkmesh and entity collision.
    /// `facing_locked` suppresses facing direction updates from collision
    /// sliding (used by CMOVE).
    /// `animation_suppressed` prevents the host from automatically
    /// triggering walk/run animations. The script is responsible for
    /// setting up any animation before the move (used by CMOVE, FMOVE).
    MoveEntity {
        entity: EntityIndex,
        target: MoveTarget,
        /// Speed source used by this movement.
        speed: MovementSpeed,
        facing_locked: bool,
        animation_suppressed: bool,
    },
    /// Perform a parabolic jump to target XY on a destination walkmesh triangle.
    ///
    /// The entity flies in a parabolic arc with linearly interpolated X/Y and
    /// kinematic Z over `duration_frames` frames. No collision is applied
    /// during the jump.
    JumpEntity {
        entity: EntityIndex,
        /// Target X coordinate in field units.
        x: f32,
        /// Target Y coordinate in field units.
        y: f32,
        /// Destination walkmesh triangle ID.
        walkmesh: u16,
        /// Number of frames for the jump arc. The JUMP opcode calls this
        /// "height" but it controls duration, not altitude.
        duration_frames: u16,
    },
    /// Set collision radius in field units.
    SetCollisionRadius { entity: EntityIndex, radius: f32 },
    /// Toggle entity solidity.
    SetEntitySolid { entity: EntityIndex, solid: bool },
    /// Set the active controllable entity.
    SetControllableEntity { entity: EntityIndex },
    /// Set model blink state for an entity.
    SetBlinkState { entity: EntityIndex, enabled: bool },
    /// Set slip state for an entity.
    SetSlipState { entity: EntityIndex, enabled: bool },
    /// Set controllable-player movement state.
    MovementControl { enabled: bool },
    /// Turn an entity toward a facing angle over time.
    TurnEntity {
        entity: EntityIndex,
        direction: FieldRotation,
        turn_side: crate::opcode::TurnSide,
        duration: FrameDuration,
        motion: InterpolationCurve,
    },
    /// Execute ladder movement.
    ClimbLadder {
        entity: EntityIndex,
        x: i16,
        y: i16,
        z: i16,
        walkmesh: u16,
        forward_key: LadderKey,
        backward_key: LadderKey,
        animation: u8,
        direction: FieldRotation,
        speed: f32,
    },
    /// Apply model display offset.
    SetEntityDisplayOffset {
        entity: EntityIndex,
        movement: OffsetMovementType,
        x: i16,
        y: i16,
        z: i16,
    },
    /// Set rotatability lock state.
    SetEntityRotatableState { entity: EntityIndex, locked: bool },
    /// Set entity movement speed in field units per second.
    SetMovementSpeed { entity: EntityIndex, speed: f32 },
    /// Set walkmesh collision lock state.
    SetWalkmeshCollisionState { walkmesh: u16, enabled: bool },
    /// Pause an entity's active movement controller.
    PauseMovement { entity: EntityIndex },
    /// Resume an entity's paused movement controller.
    ResumeMovement { entity: EntityIndex },
}
