//! Converts actor camera factors and anchors into engine presentation metadata.
//!
//! Model preparation creates these values once per package. Actor construction
//! clones them onto each placement entity. Camera binding reads them with fixed
//! points and facing while an action owns the view.

use super::scene::{vector, CameraPose};
use crate::catalog::BATTLE_SCALE;

use bevy::prelude::*;
use lifestream_formats::battle::ActorCameraSettings;

/// Supplies actor-owned camera offsets and anchors until model replacement.
#[derive(Component, Clone)]
pub(crate) struct ActorCamera {
    /// Model-owned XYZ offset multipliers converted from unsigned Q8 to dimensionless factors.
    pub factors: Vec3,
    /// Model-owned eye/focus offsets in Bevy actor-relative world units for slots zero and one.
    pub anchors: [CameraPose; 2],
    /// Model-owned focus height adjustment in Bevy Y world units; positive native height becomes negative.
    pub height: f32,
}

/// Converts native actor camera parameters at model preparation.
pub(crate) fn prepare(source: &ActorCameraSettings) -> ActorCamera {
    let [x, y, z] = source.offset_scale;
    ActorCamera {
        factors: Vec3::new(f32::from(x), f32::from(y), f32::from(z)) / 256.0,
        anchors: source.anchors.each_ref().map(|anchor| CameraPose {
            eye: vector(&anchor.position),
            focus: vector(&anchor.focus),
        }),
        height: -f32::from(source.height) * BATTLE_SCALE,
    }
}
