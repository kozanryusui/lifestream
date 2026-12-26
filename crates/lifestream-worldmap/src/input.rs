//! Converts semantic fixed input into ground movement and camera requests.
//!
//! Only active world scenes consume these requests. Input remains in semantic
//! button form until the fixed world control phase applies it.

use crate::camera::{WorldCamera, WorldCameraMode};
use lifestream_app::game::encounter::EncounterToggle;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::prelude::*;
use std::f32::consts::TAU;

/// Full shoulder yaw step in radians, corresponding to 32 native angle units.
const CAMERA_ORBIT_STEP: f32 = TAU / 128.0;
/// Diagonal shoulder yaw step in radians, corresponding to 16 native angle units.
const CAMERA_DIAGONAL_ORBIT_STEP: f32 = TAU / 256.0;

/// Holds semantic input for an authoritative world tick.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WorldIntent {
    /// Horizontal and vertical held axes in -1..=1, with Up represented by negative Z.
    pub direction: IVec2,
    /// Left stick tilt with Up represented by negative Z, or `None` inside the dead zone.
    ///
    /// The length is the tilt strength in `(0, 1]`. Ground movement follows it
    /// instead of [`Self::direction`]. Camera orbit, flight and underwater
    /// controls keep reading [`Self::direction`].
    pub stick: Option<Vec2>,
    /// Signed shoulder yaw contribution in -1..=1.
    pub orbit: i32,
    /// Camera-toggle press edge, consumed once per fixed tick.
    pub toggle_camera: bool,
    /// Held action input that supplies forward thrust while flying.
    pub thrust: bool,
    /// Held alternate input that moves an aircraft laterally.
    pub lateral: bool,
}

impl WorldIntent {
    /// Reads held directions and latched camera edges from the shared input snapshot.
    ///
    /// While the encounter button works, a press that also counts as Target
    /// does not change the camera.
    pub fn read(input: &FixedPlayerInput, encounters: &EncounterToggle) -> Self {
        let toggles_encounters = encounters.available && input.was_pressed(InputButton::Encounters);
        Self {
            direction: IVec2::new(
                i32::from(input.is_movement_held(InputButton::Right))
                    - i32::from(input.is_movement_held(InputButton::Left)),
                i32::from(input.is_movement_held(InputButton::Down))
                    - i32::from(input.is_movement_held(InputButton::Up)),
            ),
            // Stick Y points up on screen; world Up is negative Z.
            stick: input
                .movement_stick()
                .map(|stick| Vec2::new(stick.direction.x, -stick.direction.y) * stick.magnitude),
            orbit: i32::from(input.is_held(InputButton::PageNext))
                - i32::from(input.is_held(InputButton::PagePrevious)),
            toggle_camera: input.was_pressed(InputButton::Camera)
                || (input.was_pressed(InputButton::Target) && !toggles_encounters),
            thrust: input.is_held(InputButton::Ok),
            lateral: input.is_held(InputButton::Switch),
        }
    }

    /// Applies ground yaw controls and returns displacement and movement yaw in radians.
    ///
    /// On the Great Glacier (`glacier`), the camera buttons and shoulder
    /// buttons do nothing: the storm alone turns the camera. Movement there
    /// always follows the camera yaw, whatever the camera mode.
    pub fn movement(
        &self,
        camera: &mut WorldCamera,
        speed: f32,
        glacier: bool,
    ) -> (Vec2, Option<f32>) {
        let direction = self.direction.clamp(IVec2::NEG_ONE, IVec2::ONE);
        // The stick tilt scales the speed in every direction. Digital
        // diagonals move at 0.75 per axis.
        let unrotated = match &self.stick {
            Some(stick) => *stick * speed,
            None if direction.x != 0 && direction.y != 0 => direction.as_vec2() * speed * 0.75,
            None => direction.as_vec2() * speed,
        };
        let moving = self.stick.is_some() || direction != IVec2::ZERO;
        if glacier {
            // Positive X/Z planar rotation is negative rotation about the Y axis.
            let delta = Mat2::from_angle(camera.target_yaw) * unrotated;
            let heading = moving.then(|| delta.x.atan2(delta.y).rem_euclid(TAU));
            return (delta, heading);
        }
        if self.toggle_camera {
            camera.mode = if camera.mode == WorldCameraMode::Distant {
                WorldCameraMode::Rotating
            } else {
                WorldCameraMode::Distant
            };
            if camera.mode == WorldCameraMode::Distant {
                camera.target_yaw = 0.0;
            }
        }
        if self.orbit != 0 {
            camera.mode = WorldCameraMode::Rotating;
        }
        let rotating = camera.mode == WorldCameraMode::Rotating;
        if rotating {
            let horizontal = direction.x * if direction.y > 0 { -1 } else { 1 };
            let increment = if direction.y != 0 {
                CAMERA_DIAGONAL_ORBIT_STEP
            } else {
                CAMERA_ORBIT_STEP
            };
            camera.target_yaw = (camera.target_yaw
                + (self.orbit.clamp(-1, 1) + horizontal) as f32 * increment)
                .rem_euclid(TAU);
        }
        let mut delta = unrotated;
        if rotating {
            // Positive X/Z planar rotation is negative rotation about the Y axis.
            delta = Mat2::from_angle(camera.target_yaw) * delta;
        }
        let heading = moving.then(|| delta.x.atan2(delta.y).rem_euclid(TAU));
        (delta, heading)
    }
}
