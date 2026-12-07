//! Camera-related command payload types.

use crate::entity::EntityIndex;
use lifestream_types::FrameDuration;

/// Whether camera tracking continues after a camera move completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraFollowMode {
    /// Keep tracking the selected target after the movement finishes.
    FollowTarget,
    /// Stop tracking after the movement reaches its destination.
    StopFollowingTarget,
}

/// Camera bounds policy for camera movement commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraBoundsBehavior {
    /// Clamp camera coordinates to field background bounds.
    ClampToFieldBounds,
    /// Allow camera coordinates outside field background bounds.
    AllowOutOfBounds,
}

/// Destination target for camera movement commands.
///
/// Party member targets are resolved to concrete entity indices by the VM
/// dispatcher before the command is emitted. Current-playable scroll commands
/// that settle into entity-follow mode capture the selected entity before
/// emission, while normal playable follow remains semantic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraTarget {
    /// Move to the host's current player-controlled field entity.
    PlayableCharacter {
        /// Whether tracking continues after the move completes.
        follow_mode: CameraFollowMode,
    },
    /// Move to a script entity's position.
    Entity {
        /// Script entity index in field script table units.
        entity: EntityIndex,
        /// Whether tracking continues after the move completes.
        follow_mode: CameraFollowMode,
    },
    /// Move to explicit field viewport coordinates.
    Coordinates {
        /// X coordinate in logical field pixels.
        x: i16,
        /// Y coordinate in logical field pixels.
        y: i16,
    },
}

/// Movement shape for camera commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraMovement {
    /// Snap immediately to the target.
    Instant,
    /// Move at a constant rate for a scripted duration.
    Linear { duration: FrameDuration },
    /// Move with cosine ease-in/ease-out interpolation for a scripted duration.
    Cosine { duration: FrameDuration },
}

/// Camera shake command payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraShake {
    /// Stop camera shake and return offsets to rest.
    Stop,
    /// Shake only along the X axis.
    X {
        amplitude: u8,
        duration: FrameDuration,
    },
    /// Shake only along the Y axis.
    Y {
        amplitude: u8,
        duration: FrameDuration,
    },
    /// Shake along both X and Y axes.
    XY {
        x_amplitude: u8,
        x_duration: FrameDuration,
        y_amplitude: u8,
        y_duration: FrameDuration,
    },
}

/// A camera operation that scripts send to the [`crate::FieldHost`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraCommand {
    /// Move camera using a target, movement shape, and bounds policy.
    MoveCamera {
        target: CameraTarget,
        movement: CameraMovement,
        bounds: CameraBoundsBehavior,
    },
    /// Shakes the camera along X, Y or both axes; `SHAKE` sends it.
    ShakeCamera { shake: CameraShake },
    /// Set the camera view-height offset. This scalar value is added to
    /// the current playable character's world-space Z before camera follow
    /// projection runs.
    SetViewHeightOffset {
        /// Target offset value in world units.
        z_offset: i16,
        /// Transition shape to reach the target offset.
        transition: CameraMovement,
    },
}
