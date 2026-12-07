//! Camera shake controller.
//!
//! Lifecycle: a [`CameraShakeController`] component is spawned on demand
//! when a [`FieldCameraShakeMessage`] arrives. The controller updates each
//! frame and despawns once both axes are disabled and have eased back to
//! zero. The current offset is consumed by
//! [`crate::camera::position::camera_positioning_update_camera_window`]
//! when computing the final [`super::projection::FieldPerspectiveProjection`]
//! offset, so disabling shake naturally clears it without any reset step.

use crate::FieldSceneEntity;
use lifestream_app::game::GameRandom;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::InterpolationCurve;
use rand::{rngs::SmallRng, RngExt};

use std::time::Duration;

/// One axis of a [`FieldCameraShakeMessage`]: either start/replace shake on
/// this axis with the given parameters, or stop it (`None`).
#[derive(Debug, Clone)]
pub(crate) struct AxisShakeRequest {
    /// Pulse amplitude in logical field pixels.
    pub amplitude: f32,
    /// Wall-clock duration of one cosine pulse, resolved once from the
    /// script's FF7 base-rate frame count by the dispatcher.
    pub pulse_duration: Duration,
}

/// Sets or clears camera shake. Each invocation specifies both axes
/// independently; `None` disables that axis.
///
/// In the raw shake-type byte of the script request, bit `0` sets the X axis state and bit `1` sets the Y axis state.
#[derive(Message, Debug, Clone)]
pub(crate) struct FieldCameraShakeMessage {
    /// X axis request, or `None` to disable.
    pub x: Option<AxisShakeRequest>,
    /// Y axis request, or `None` to disable.
    pub y: Option<AxisShakeRequest>,
}

/// State machine phase for one shake axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShakePhase {
    /// No active pulse. May still be easing back toward zero.
    Idle,
    /// Cosine-interpolating from `prev_target` to `curr_target`.
    Active,
}

/// Per-axis shake state.
#[derive(Debug, Clone)]
struct AxisShake {
    /// Whether this axis is currently driven (script enabled it).
    enabled: bool,
    /// Pulse amplitude in pixels.
    amplitude: f32,
    /// Wall-clock duration of one cosine pulse.
    pulse_duration: Duration,
    /// Current phase of the per-axis state machine.
    phase: ShakePhase,
    /// Source value for the active cosine interpolation.
    prev_target: f32,
    /// Destination value for the active cosine interpolation.
    curr_target: f32,
    /// Elapsed wall-clock time within the current pulse.
    elapsed: Duration,
    /// Currently applied offset in pixels, written to the camera each frame.
    current_offset: f32,
}

impl AxisShake {
    /// Builds a disabled axis at rest.
    fn disabled() -> Self {
        Self {
            enabled: false,
            amplitude: 0.0,
            pulse_duration: Duration::ZERO,
            phase: ShakePhase::Idle,
            prev_target: 0.0,
            curr_target: 0.0,
            elapsed: Duration::ZERO,
            current_offset: 0.0,
        }
    }

    /// Applies a request to start/replace shake on this axis. Resets the
    /// pulse so the next update picks a fresh random target.
    fn apply_request(&mut self, request: &AxisShakeRequest) {
        self.enabled = true;
        self.amplitude = request.amplitude;
        self.pulse_duration = request.pulse_duration;
        self.phase = ShakePhase::Idle;
        self.prev_target = self.current_offset;
        self.curr_target = 0.0;
        self.elapsed = Duration::ZERO;
    }

    /// Whether the axis can be retired (no active pulse and offset is zero).
    fn is_at_rest(&self) -> bool {
        !self.enabled && self.phase == ShakePhase::Idle && self.current_offset == 0.0
    }

    /// Advances the axis state machine by `dt`, writes the result into
    /// `current_offset`, and uses `rng` to pick alternating-sign pulse
    /// targets when needed.
    fn advance(&mut self, dt: Duration, rng: &mut SmallRng) {
        self.elapsed = self.elapsed.saturating_add(dt);
        let pulse_done = self.elapsed >= self.pulse_duration;

        match (self.enabled, &self.phase) {
            // Just-enabled: pick a first target and start a pulse.
            (true, ShakePhase::Idle) => {
                self.curr_target = next_pulse_target(self.amplitude, self.prev_target, rng);
                self.phase = ShakePhase::Active;
                self.elapsed = Duration::ZERO;
                self.current_offset = self.prev_target;
            }
            // Mid-pulse while still enabled.
            (true, ShakePhase::Active) => {
                if pulse_done {
                    self.prev_target = self.curr_target;
                    self.curr_target = next_pulse_target(self.amplitude, self.prev_target, rng);
                    self.elapsed = Duration::ZERO;
                    self.current_offset = self.prev_target;
                } else {
                    self.step();
                }
            }
            // Just-disabled: finish the in-flight pulse, then begin easing
            // toward zero.
            (false, ShakePhase::Active) => {
                if pulse_done {
                    self.prev_target = self.curr_target;
                    self.curr_target = 0.0;
                    self.elapsed = Duration::ZERO;
                    self.phase = ShakePhase::Idle;
                    self.current_offset = self.prev_target;
                } else {
                    self.step();
                }
            }
            // Disabled and idle: ease back to zero if not already there.
            (false, ShakePhase::Idle) => {
                if self.current_offset == 0.0 {
                    self.elapsed = Duration::ZERO;
                } else if pulse_done {
                    self.prev_target = 0.0;
                    self.curr_target = 0.0;
                    self.elapsed = Duration::ZERO;
                    self.current_offset = 0.0;
                } else {
                    self.step();
                }
            }
        }
    }

    /// Cosine-eases `current_offset` from `prev_target` toward `curr_target`
    /// based on the current pulse progress.
    fn step(&mut self) {
        let t = InterpolationCurve::Cosine.progress(self.elapsed, self.pulse_duration);
        self.current_offset = self.prev_target + (self.curr_target - self.prev_target) * t;
    }
}

/// Picks a new pulse target with the opposite sign of the previous target so
/// the camera oscillates around zero. The first pulse (when `prev` is zero)
/// chooses a random sign.
fn next_pulse_target(amplitude: f32, prev: f32, rng: &mut SmallRng) -> f32 {
    let magnitude = rng.random_range(0.0..=1.0) * amplitude;
    if prev > 0.0 {
        -magnitude
    } else if prev < 0.0 {
        magnitude
    } else {
        let sign = if rng.random_range(0..2) == 0 {
            1.0
        } else {
            -1.0
        };
        sign * magnitude
    }
}

/// Per-field-instance shake state. Spawned on demand when a
/// [`FieldCameraShakeMessage`] arrives and despawned once both axes are
/// disabled and have eased back to zero.
#[derive(Component, Debug)]
pub(crate) struct CameraShakeController {
    x: AxisShake,
    y: AxisShake,
}

impl CameraShakeController {
    /// Builds a controller with both axes disabled.
    fn new() -> Self {
        Self {
            x: AxisShake::disabled(),
            y: AxisShake::disabled(),
        }
    }

    /// Returns the currently applied X shake offset in pixels.
    pub(crate) fn x_offset(&self) -> f32 {
        self.x.current_offset
    }

    /// Returns the currently applied Y shake offset in pixels.
    pub(crate) fn y_offset(&self) -> f32 {
        self.y.current_offset
    }

    /// Applies a message to the controller, updating per-axis state.
    fn apply_message(&mut self, message: &FieldCameraShakeMessage) {
        match &message.x {
            Some(request) => self.x.apply_request(request),
            None => self.x.enabled = false,
        }
        match &message.y {
            Some(request) => self.y.apply_request(request),
            None => self.y.enabled = false,
        }
    }
}

/// Receives shake messages and spawns or updates the
/// [`CameraShakeController`] entity.
pub(crate) fn camera_shake_apply_message(
    mut commands: Commands,
    mut messages: MessageReader<FieldCameraShakeMessage>,
    mut existing: Query<&mut CameraShakeController>,
) {
    for message in messages.read() {
        if let Ok(mut controller) = existing.single_mut() {
            controller.apply_message(message);
            continue;
        }

        // No existing controller. Skip pure stop messages.
        if message.x.is_none() && message.y.is_none() {
            continue;
        }

        let mut controller = CameraShakeController::new();
        controller.apply_message(message);
        commands.spawn((FieldSceneEntity::new(), controller));
    }
}

/// Advances each shake axis by elapsed wall-clock time and despawns the
/// controller once both axes are disabled and at rest.
pub(crate) fn camera_shake_update(
    mut commands: Commands,
    time: Res<Time>,
    mut controllers: Query<(Entity, &mut CameraShakeController)>,
    mut random: ResMut<GameRandom>,
) {
    let dt = time.delta();

    for (entity, mut controller) in controllers.iter_mut() {
        let CameraShakeController { x, y } = controller.as_mut();
        x.advance(dt, &mut random.rng);
        y.advance(dt, &mut random.rng);

        if x.is_at_rest() && y.is_at_rest() {
            commands.entity(entity).despawn();
        }
    }
}
