//! Entity movement, animation, and speed payload types.

use crate::entity::EntityIndex;

/// Frame selection for an animation playback operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationFrameSelection {
    /// Play the full animation clip.
    Full,
    /// Play only a subset of frames.
    Range { first: u8, last: u8 },
}

/// Final pose behavior after one-shot animation playback.
///
/// `ANIME` and `CANIM` return to the active loop animation when the
/// one-shot completes. `ANIM!` and `CANM!` hold the final sampled frame
/// until another animation command starts a new clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationCompletionMode {
    /// Resume the active loop animation after the one-shot completes.
    ReturnToLoop,
    /// Keep the model posed at the last frame.
    HoldLastFrame,
}

/// Playback mode for animation commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationPlaybackMode {
    /// Loop continuously until another animation command interrupts it.
    Loop,
    /// Play once with explicit completion behavior and frame selection.
    Once {
        completion: AnimationCompletionMode,
        frames: AnimationFrameSelection,
    },
}

/// Interpolation curve used by time-based transitions such as turns and
/// display offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpolationCurve {
    /// Constant speed (linear interpolation).
    Linear,
    /// Cosine ease-in/ease-out.
    Cosine,
}

impl InterpolationCurve {
    /// Computes the interpolation progress factor in `[0.0, 1.0]` from
    /// elapsed and total duration.
    ///
    /// Returns `1.0` when the duration is zero or elapsed exceeds duration.
    pub fn progress(&self, elapsed: std::time::Duration, duration: std::time::Duration) -> f32 {
        let duration_secs = duration.as_secs_f32();
        if duration_secs <= 0.0 {
            return 1.0;
        }
        self.ease(elapsed.as_secs_f32() / duration_secs)
    }

    /// Applies the curve to a linear `fraction` of the transition.
    ///
    /// The fraction is clamped to `[0.0, 1.0]`; the result is in the same range.
    pub fn ease(&self, fraction: f32) -> f32 {
        let normalized = fraction.clamp(0.0, 1.0);
        match self {
            Self::Linear => normalized,
            Self::Cosine => 0.5 - 0.5 * (std::f32::consts::PI * normalized).cos(),
        }
    }
}

/// Movement target for entity movement commands.
///
/// Coordinate targets (MOVE, CMOVE, FMOVE) are fully resolved at opcode time.
/// Entity targets (MOVA, PMOVA) carry the target entity index so the host
/// can re-evaluate the target position and collision radius every frame,
/// matching the original game's dynamic chase/follow behavior.
#[derive(Debug, Clone, PartialEq)]
pub enum MoveTarget {
    /// Fixed coordinate target. The entity moves to this exact position.
    Position {
        /// Target X coordinate in field units (f32 cast from the raw i16 opcode value).
        x: f32,
        /// Target Y coordinate in field units (f32 cast from the raw i16 opcode value).
        y: f32,
    },
    /// Dynamic entity target. The host re-evaluates the target entity's
    /// position each frame, providing chase/follow behavior.
    Entity {
        /// The entity to track.
        entity: EntityIndex,
        /// Pre-computed arrival slack in field units: `sqrt(4096) * field_scale`.
        /// The host combines this with both entities' collision radii per
        /// frame to compute the stop distance:
        /// `stop = sqrt((mover_radius + target_radius)^2 + arrival_slack^2)`.
        arrival_slack: f32,
    },
}

/// Movement speed source for scripted movement controllers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MovementSpeed {
    /// Use the entity's current movement speed in field units per second.
    Entity,
    /// Use the given speed in field units per second for this movement.
    Override {
        /// Movement speed in field units per second.
        speed: f32,
    },
}

/// Input key used during ladder movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderKey {
    /// Up directional key.
    Up,
    /// Down directional key.
    Down,
    /// Left directional key.
    Left,
    /// Right directional key.
    Right,
}
