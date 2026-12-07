//! Applies the camera commands of field scripts.
//!
//! Moves become a [`CameraMoveRequest`] in [`FieldSimulation::camera`];
//! shakes and view-height changes become camera messages.

use crate::camera::{
    position::{CameraFollowTarget, CameraMoveRequest, CameraMoveTarget},
    shake::{AxisShakeRequest, FieldCameraShakeMessage},
    view_height::{FieldCameraViewHeightMessage, ViewHeightTransition},
};
use crate::simulation::FieldSimulation;

use bevy::ecs::message::MessageWriter;
use lifestream_types::FrameDuration;
use lifestream_vm_field::{
    CameraBoundsBehavior, CameraCommand, CameraFollowMode, CameraMovement, CameraShake,
    CameraTarget, InterpolationCurve,
};
use log::warn;

/// Applies a camera command of a field script.
///
/// A move replaces any earlier move of the same tick in
/// [`FieldSimulation::camera`] and marks the scroll as running; the camera
/// system takes the move in the following apply phase. Shakes and view-height
/// changes go to their camera systems as messages.
pub(super) fn apply(
    command: CameraCommand,
    simulation: &mut FieldSimulation,
    shakes: &mut MessageWriter<FieldCameraShakeMessage>,
    view_heights: &mut MessageWriter<FieldCameraViewHeightMessage>,
) {
    match command {
        CameraCommand::MoveCamera {
            target,
            movement,
            bounds,
        } => {
            let clamp_to_bounds = matches!(bounds, CameraBoundsBehavior::ClampToFieldBounds);
            let (move_target, follow_after) = match target {
                CameraTarget::Entity {
                    entity: entity_index,
                    follow_mode,
                } => {
                    let Some(bevy_entity) = simulation.entity(&entity_index) else {
                        warn!(
                            "Camera move target entity {} has no spawned field entity; skipping",
                            entity_index,
                        );
                        return;
                    };
                    let follow = match follow_mode {
                        CameraFollowMode::FollowTarget => {
                            Some(CameraFollowTarget::Entity(bevy_entity))
                        }
                        CameraFollowMode::StopFollowingTarget => None,
                    };
                    (CameraMoveTarget::Entity(bevy_entity), follow)
                }
                CameraTarget::PlayableCharacter { follow_mode } => {
                    let follow = match follow_mode {
                        CameraFollowMode::FollowTarget => {
                            Some(CameraFollowTarget::PlayableCharacter)
                        }
                        CameraFollowMode::StopFollowingTarget => None,
                    };
                    (CameraMoveTarget::PlayableCharacter, follow)
                }
                CameraTarget::Coordinates { x, y } => (
                    CameraMoveTarget::Coordinates(f32::from(-x), f32::from(y)),
                    None,
                ),
            };
            // Map the movement shape to an interpolation curve and a frame count.
            let (curve, duration) = match movement {
                CameraMovement::Instant => (None, FrameDuration(0)),
                CameraMovement::Linear { duration } => (Some(InterpolationCurve::Linear), duration),
                CameraMovement::Cosine { duration } => (Some(InterpolationCurve::Cosine), duration),
            };
            simulation.camera.move_request = Some(CameraMoveRequest {
                target: move_target,
                curve,
                duration,
                follow_after,
                clamp_to_bounds,
            });
        }
        CameraCommand::ShakeCamera { shake } => {
            let (x, y) = build_shake_axes(&shake);
            shakes.write(FieldCameraShakeMessage { x, y });
        }
        CameraCommand::SetViewHeightOffset {
            z_offset,
            transition,
        } => {
            // Frame durations are converted to wall-clock time once here so
            // the per-frame view-height update can advance with `Time::delta()`.
            let transition = match transition {
                CameraMovement::Instant => ViewHeightTransition::Instant,
                CameraMovement::Linear { duration } => ViewHeightTransition::Linear {
                    duration: duration.as_duration(),
                },
                CameraMovement::Cosine { duration } => ViewHeightTransition::Cosine {
                    duration: duration.as_duration(),
                },
            };
            view_heights.write(FieldCameraViewHeightMessage {
                target: f32::from(z_offset),
                transition,
            });
        }
    }
}

/// Translates a VM [`CameraShake`] into per-axis engine shake requests.
///
/// `Stop` clears both axes. `X`, `Y`, and `XY` set their respective axes
/// and clear the others: the two-bit enable mask of the script request
/// always overwrites both axes.
fn build_shake_axes(shake: &CameraShake) -> (Option<AxisShakeRequest>, Option<AxisShakeRequest>) {
    match shake {
        CameraShake::Stop => (None, None),
        CameraShake::X {
            amplitude,
            duration,
        } => (Some(axis_request(*amplitude, duration)), None),
        CameraShake::Y {
            amplitude,
            duration,
        } => (None, Some(axis_request(*amplitude, duration))),
        CameraShake::XY {
            x_amplitude,
            x_duration,
            y_amplitude,
            y_duration,
        } => (
            Some(axis_request(*x_amplitude, x_duration)),
            Some(axis_request(*y_amplitude, y_duration)),
        ),
    }
}

/// Builds an [`AxisShakeRequest`] from script-side amplitude (raw byte) and
/// duration. The amplitude byte is treated as pixels; the FF7-frame duration
/// is converted once to wall-clock time so the per-frame shake update can
/// advance directly with `Time::delta()`.
fn axis_request(amplitude: u8, duration: &FrameDuration) -> AxisShakeRequest {
    AxisShakeRequest {
        amplitude: f32::from(amplitude),
        pulse_duration: duration.as_duration(),
    }
}
