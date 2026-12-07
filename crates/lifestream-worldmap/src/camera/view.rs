//! Builds interpolated world views.
//!
//! View transforms use Bevy Y-up coordinates. Render interpolation never
//! changes simulation-owned camera targets or terrain contacts.

use super::WorldCamera;
use crate::angle;
use bevy::prelude::*;
use lifestream_fixed::Angle;
use std::f32::consts::PI;

/// World camera-height divisor before height adjusts the viewing tangent.
const HEIGHT_TANGENT_DIVISOR: f32 = 16.0;
/// Largest authored viewing tangent ratio.
const MAX_ELEVATION_TANGENT: f32 = 511.0 / 256.0;

impl WorldCamera {
    /// Interpolates the view transform relative to a world focus in Y-up axes.
    pub fn view(&self, fraction: f32, focus_height: f32) -> Transform {
        let alpha = fraction.clamp(0.0, 1.0);
        let yaw = self.previous.yaw + angle::delta(self.previous.yaw, self.current.yaw) * alpha;
        let pitch = self.previous.pitch.lerp(self.current.pitch, alpha);
        let distance = self.previous.distance.lerp(self.current.distance, alpha);
        let height = self.previous.height.lerp(self.current.height, alpha);
        // Flight blends the pitch toward native `(height >> 5) + 0x6d6`, which
        // tilts the view down further the higher the aircraft flies.
        let blend = self
            .previous
            .flight_blend
            .lerp(self.current.flight_blend, alpha);
        let flight_pitch = Angle::radians_from_units((((height as i32) >> 5) + 0x6d6) as f32);
        let pitch = pitch.lerp(flight_pitch, blend);
        let elevation = PI - pitch;
        // Native height correction divides follow height by 16 before adjusting
        // the tangent; the authored table spans ratios 0 through 511/256.
        let elevation = ((distance * elevation.sin() + height / HEIGHT_TANGENT_DIVISOR)
            / (distance * elevation.cos()))
        .clamp(0.0, MAX_ELEVATION_TANGENT)
        .atan();
        let horizontal = elevation.cos() * distance;
        let target = Vec3::Y * (height - focus_height);
        let mut view = Transform::from_translation(
            target
                + Vec3::new(
                    -yaw.sin() * horizontal,
                    elevation.sin() * distance,
                    yaw.cos() * horizontal,
                ),
        )
        .looking_at(target, Vec3::Y);
        view.rotation *= Quat::from_rotation_z(self.previous.bank.lerp(self.current.bank, alpha));
        view
    }
}
