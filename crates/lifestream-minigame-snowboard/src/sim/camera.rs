//! Places the snowboard camera.
//!
//! The camera keeps three angles (pitch, yaw, roll in radians), a target
//! point and an eye offset in view axes. A point maps to view axes as
//! `R * (point - target) + eye + (0, lift, 0)` with `R = Rx * Ry * Rz` of the
//! angles; view axes point right, down and forward.
//!
//! During the race the camera follows the rider ([`SnowboardSim::follow_camera`]);
//! the intro, the results and the story finish use the scripted angles and
//! eye of [`SnowboardSim::fixed_camera`].
//!
//! # Coordinate space
//!
//! Targets use world units relative to the course origin of the current
//! step, Y pointing down. The lift is in screen pixels of the 640 by 480
//! frame and moves the camera along the view Y axis.

use super::{
    math::{turn_toward, wrap_radians, RADIANS_PER_UNIT, UNITS_PER_RADIAN},
    SnowboardSim,
};
use crate::{
    data,
    tables::{CameraYaw, FLAT_CAMERA},
};
use lifestream_fixed::Angle;

use bevy::math::{Mat3, Vec3};
use std::f32::consts::PI;

/// Vertical field of view in degrees: `0x4260999a`.
pub(crate) const FIELD_OF_VIEW: f32 = 56.15;
/// Near plane distance in world units.
pub(crate) const NEAR: f32 = 64.0;
/// Far plane distance in world units.
pub(crate) const FAR: f32 = 16384.0;
/// Frame height in pixels.
const FRAME_HEIGHT: f32 = 480.0;
/// Race eye offset in view axes: `(0, 128, 320)`.
const RACE_EYE: [f32; 3] = [0.0, 128.0, 320.0];

/// Holds the camera of a tick.
#[derive(Debug, Clone)]
pub(crate) struct Camera {
    /// Pitch, yaw and roll in radians.
    pub angles: [f32; 3],
    /// Target relative to the course origin in world units.
    pub target: [f32; 3],
    /// Eye offset in view axes.
    pub eye: [f32; 3],
    /// Upward shift that keeps the rider on screen, in pixels.
    pub lift: f32,
    /// Scripted camera: pitch, yaw, roll, unused, eye X, Y, Z, unused.
    pub script: [i16; 8],
    /// Orbit speed of the result camera.
    pub orbit: i16,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            angles: [0.0, PI, 0.0],
            target: [0.0; 3],
            eye: RACE_EYE,
            lift: 0.0,
            script: data::INTRO_CAMERA_START,
            orbit: 0,
        }
    }
}

impl Camera {
    /// Returns the view rotation `Rx * Ry * Rz` of the angles.
    pub(crate) fn rotation(&self) -> Mat3 {
        Mat3::from_rotation_x(self.angles[0])
            * Mat3::from_rotation_y(self.angles[1])
            * Mat3::from_rotation_z(self.angles[2])
    }

    /// Returns a point in view axes, before the lift.
    pub(crate) fn to_view(&self, point: [f32; 3]) -> Vec3 {
        self.rotation() * (Vec3::from(point) - Vec3::from(self.target)) + Vec3::from(self.eye)
    }
}

/// Returns the screen Y in pixels of a point in view axes.
fn screen_y(view: Vec3) -> f32 {
    let scale = (FIELD_OF_VIEW.to_radians() * 0.5).tan();
    FRAME_HEIGHT * 0.5 * (1.0 + view.y / (view.z * scale))
}

impl SnowboardSim {
    /// Places the camera from the scripted angles and eye with the target
    /// at the rider.
    pub(crate) fn fixed_camera(&mut self) {
        let script = self.camera.script;
        self.camera.target = self.render_position();
        self.camera.angles = [
            f32::from(script[0]) * RADIANS_PER_UNIT,
            wrap_radians(
                f32::from(script[1].wrapping_sub(self.segment_heading)) * RADIANS_PER_UNIT,
            ),
            f32::from(script[2]) * RADIANS_PER_UNIT,
        ];
        self.camera.eye = [
            f32::from(script[4]),
            f32::from(script[5]),
            f32::from(script[6]),
        ];
        self.camera.lift = 0.0;
    }

    /// Turns the result camera around the rider and lowers the eye.
    pub(crate) fn orbit_camera(&mut self) {
        if self.camera.orbit < 0x40 {
            self.camera.orbit += 1;
        }
        self.camera.script[1] = self.camera.script[1].wrapping_sub(self.camera.orbit >> 4);
        if self.camera.script[5] > 0x30 {
            self.camera.script[5] -= 1;
        }
        if self.camera.script[6] > 0x100 {
            self.camera.script[6] -= 1;
        }
        self.fixed_camera();
    }

    /// Moves the race camera target to the rider and the ground line of
    /// the segment.
    ///
    /// The target height is the lower of the ground line height and the
    /// rider height plus `0x40` (Y down). The ground line runs from the
    /// segment's first row to its last row along the segment length or, on
    /// a curve, along the arc.
    pub(crate) fn camera_target(&mut self) {
        let Some(placement) = self.run.step(self.track.course, self.track.step) else {
            return;
        };
        let Some(segment) = self.run.segment(self.track.course, self.track.step) else {
            return;
        };
        let height = |index: usize| i32::from(super::course::vertex(segment, index)[1]);
        let origin_y = placement.origin[1];
        let start = ((origin_y * 2 + height(6)) >> 1) - self.origin[1];
        let end = ((origin_y * 2 + height(42) + height(48)) >> 1) - self.origin[1];
        let along = if segment.curve == 0 {
            let length = i32::from(super::course::vertex(segment, 5)[3]);
            if length == 0 {
                0
            } else {
                ((end - start) * i32::from(self.track.local[2])) / length
            }
        } else if segment.arc == 0 {
            0
        } else {
            ((end - start) * i32::from(self.curve_angle).abs()) / i32::from(segment.arc)
        };
        let ground = along + start;
        let rider = ((self.body.position[1] * 0.000_244_140_63) as i32 - self.origin[1]) + 0x40;
        self.camera.target = [
            self.body.position[0] * 0.000_244_140_63 - self.origin[0] as f32,
            ground.min(rider) as f32,
            self.body.position[2] * 0.000_244_140_63 - self.origin[2] as f32,
        ];
    }

    /// Turns the race camera toward the motion or the slope, sets the pitch
    /// of the segment and lifts the view to keep the rider on screen.
    pub(crate) fn follow_camera(&mut self) {
        if self.track.step < 0 {
            return;
        }
        let slope = i32::from(self.slope as i16);
        let mode = data::CAMERA_MODES.get(self.body.state.index());
        let target = match mode {
            Some(CameraYaw::FollowMotion) if self.body.speed < 0x81 => Some(slope),
            Some(CameraYaw::FollowMotion) => {
                let x = self.body.velocity[0] as i32;
                let z = self.body.velocity[2] as i32;
                // The camera faces against the rider's velocity, so both
                // components are negated.
                Some(Angle::atan2_degrees(-x, -z).0 & 0xfff)
            }
            Some(CameraYaw::FollowSlope) => Some(slope),
            Some(CameraYaw::Keep) | None => None,
        };
        if let Some(mut target) = target {
            let difference = (target - slope) & 0xfff;
            if 0x400 < difference && difference < 0xc00 {
                target = (target + 0x800) & 0xfff;
            }
            let difference = (target - slope) & 0xfff;
            if 0x200 < difference && difference < 0x800 {
                target = slope + 0x200;
            } else if 0x800 < difference && difference < 0xe00 {
                target = slope - 0x200;
            }
            let rate = (i32::from(self.body.speed) >> 4).max(4);
            let target = (0x800 - target) & 0xfff;
            self.camera.angles[1] = turn_toward(
                target as f32 * RADIANS_PER_UNIT,
                self.camera.angles[1],
                rate as f32 * RADIANS_PER_UNIT,
            );
        }
        let flat = self
            .run
            .step(self.track.course, self.track.step)
            .is_some_and(|step| step.flags & FLAT_CAMERA != 0);
        let mut pitch = if flat {
            0x20
        } else if self.body.air < 9 {
            self.run
                .segment(self.track.course, self.track.step)
                .map_or(0, |segment| i32::from(segment.camera) * 3)
        } else {
            0x80
        };
        pitch += 0x40;
        let delta = (pitch - (self.camera.angles[0] * UNITS_PER_RADIAN) as i32).clamp(-4, 4);
        self.camera.angles[0] += delta as f32 * RADIANS_PER_UNIT;
        self.camera.angles[2] = 0.0;
        self.camera.eye = RACE_EYE;
        self.camera.lift = 0.0;
        let y = screen_y(self.camera.to_view(self.render_position()));
        let limit = FRAME_HEIGHT * 0.85;
        self.camera.lift = if y < 0.0 {
            -y
        } else if y > limit {
            -(y - limit)
        } else {
            0.0
        };
    }
}
