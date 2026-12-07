//! Camera view-height offset controller.
//!
//! Lifecycle: a single [`FieldCameraViewHeight`] resource holds a scalar
//! offset that is added to the playable character's vertical world axis
//! (FF7 `Z`) before the camera follow projection. Field load starts it at the
//! field's focus height. The offset is set or animated by
//! [`FieldCameraViewHeightMessage`]; values persist across the field's
//! lifetime and are not auto-cleared.
//!
//! The offset is consumed by
//! [`crate::camera::position::camera_positioning_update_camera_window`]
//! when computing the follow position.

use crate::Field;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::InterpolationCurve;
use std::time::Duration;

/// Per-message transition shape. `Instant` snaps the offset on receipt;
/// `Linear` and `Cosine` animate from the current offset toward `target`
/// over `duration`.
#[derive(Debug, Clone)]
pub(crate) enum ViewHeightTransition {
    /// Snap to `target` immediately.
    Instant,
    /// Linearly interpolate from the current offset to `target`.
    Linear {
        /// Wall-clock duration of the interpolation.
        duration: Duration,
    },
    /// Cosine ease from the current offset to `target`.
    Cosine {
        /// Wall-clock duration of the interpolation.
        duration: Duration,
    },
}

/// Sets a new view-height offset, optionally animated over time.
///
/// The raw mode byte of the script request selects
/// instant, linear, or cosine application of a banked target offset.
#[derive(Message, Debug, Clone)]
pub(crate) struct FieldCameraViewHeightMessage {
    /// Target offset in FF7 field pixels. Added to the player's `Z`
    /// world coordinate before projection.
    pub target: f32,
    /// Transition to apply when reaching the target.
    pub transition: ViewHeightTransition,
}

/// Active animation state when a transition is in flight.
#[derive(Debug, Clone)]
struct ViewHeightAnimation {
    /// Source value at animation start.
    start: f32,
    /// Destination value at animation end.
    target: f32,
    /// Curve driving the interpolation.
    curve: InterpolationCurve,
    /// Total wall-clock duration of the animation.
    duration: Duration,
    /// Elapsed wall-clock time since animation start.
    elapsed: Duration,
}

/// Persistent view-height offset state for the active field.
///
/// `current` is the value applied to the camera follow position each
/// frame. While `animation` is `Some`, the per-frame update advances
/// the interpolation and writes the result back into `current`.
#[derive(Resource, Debug)]
pub(crate) struct FieldCameraViewHeight {
    /// Currently applied offset in FF7 field pixels.
    current: f32,
    /// In-flight animation, if any.
    animation: Option<ViewHeightAnimation>,
}

impl FieldCameraViewHeight {
    /// Returns the current applied offset in field pixels.
    pub(crate) fn current(&self) -> f32 {
        self.current
    }

    /// Applies a message, replacing any in-flight animation.
    fn apply_message(&mut self, message: &FieldCameraViewHeightMessage) {
        match &message.transition {
            ViewHeightTransition::Instant => {
                self.current = message.target;
                self.animation = None;
            }
            ViewHeightTransition::Linear { duration } => {
                self.animation = Some(ViewHeightAnimation {
                    start: self.current,
                    target: message.target,
                    curve: InterpolationCurve::Linear,
                    duration: *duration,
                    elapsed: Duration::ZERO,
                });
            }
            ViewHeightTransition::Cosine { duration } => {
                self.animation = Some(ViewHeightAnimation {
                    start: self.current,
                    target: message.target,
                    curve: InterpolationCurve::Cosine,
                    duration: *duration,
                    elapsed: Duration::ZERO,
                });
            }
        }
    }

    /// Advances any in-flight animation by `dt` and writes the
    /// interpolated value into `current`. Drops the animation once it
    /// reaches its target.
    fn advance(&mut self, dt: Duration) {
        let Some(animation) = self.animation.as_mut() else {
            return;
        };

        animation.elapsed = animation.elapsed.saturating_add(dt);
        let done = animation.elapsed >= animation.duration;
        let t = animation
            .curve
            .progress(animation.elapsed, animation.duration);
        self.current = animation.start + (animation.target - animation.start) * t;

        if done {
            self.current = animation.target;
            self.animation = None;
        }
    }
}

/// Inserts the view-height offset resource at field load.
///
/// The offset starts at the field's section-7 focus height. Field `eleout`
/// stores `92`, which raises the follow target, so the camera shows the
/// elevator platform instead of the area below it.
pub(crate) fn camera_view_height_init(mut commands: Commands, field: Res<Field>) {
    commands.insert_resource(FieldCameraViewHeight {
        current: f32::from(field.fld.camera_focus_height),
        animation: None,
    });
}

/// Receives view-height messages and updates the resource.
pub(crate) fn camera_view_height_apply_message(
    mut messages: MessageReader<FieldCameraViewHeightMessage>,
    mut view_height: ResMut<FieldCameraViewHeight>,
) {
    for message in messages.read() {
        view_height.apply_message(message);
    }
}

/// Advances any in-flight view-height animation by elapsed wall-clock
/// time.
pub(crate) fn camera_view_height_update(
    time: Res<Time>,
    mut view_height: ResMut<FieldCameraViewHeight>,
) {
    view_height.advance(time.delta());
}
