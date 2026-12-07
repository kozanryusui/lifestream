//! Follows model point frames for point-placed mesh clips on the fixed clock.
//!
//! Invocation binding samples the frame at birth. Live clips sample it again on
//! every unpaused fixed update after actor publication; birth clips keep it.
//! Presentation interpolates the frame and applies the clip's local pose in it.

use crate::effect::position::PositionBinding;

use bevy::prelude::*;

/// Binds a mesh clip to a model point frame until the clip retires or its parent cancels.
pub(crate) struct MeshPoint {
    /// Birth-bound point source; absence keeps the birth frame throughout the clip.
    pub source: Option<PositionBinding>,
    /// Controller-owned previous frame in Bevy world units and axes.
    pub previous: Transform,
    /// Controller-owned current frame in Bevy world units and axes.
    pub current: Transform,
}

impl MeshPoint {
    /// Interpolates the point frame by a render fraction in `0..=1`.
    pub(super) fn pose(&self, fraction: f32) -> Transform {
        Transform {
            translation: self
                .previous
                .translation
                .lerp(self.current.translation, fraction),
            rotation: self
                .previous
                .rotation
                .slerp(self.current.rotation, fraction),
            scale: self.previous.scale.lerp(self.current.scale, fraction),
        }
    }
}
