//! Places logical viewport geometry in the current battle camera's perspective.
//!
//! Mesh presentation owns the interpolated local pose. This module converts its
//! pixel basis into world units without changing fixed samples or game clocks.

use super::ScreenCenter;
use crate::{
    catalog::BATTLE_SCALE,
    effect::{capture::viewport_point, recipe::HISTORY_SIZE},
};

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;

/// Converts a logical viewport origin into a camera-aligned world basis.
///
/// A projected origin follows its world point through the current camera pose
/// and projection, so it moves with the camera on every rendered frame.
///
/// Local X points right, Y up and Z toward the viewer. XY units are logical
/// viewport pixels; local Z uses the vertical pixel scale. Without `units` the
/// plane lies four near-plane distances from the camera to leave depth for
/// rotating geometry. With `units` native view units per pixel, the plane lies
/// at native view depth `units * focal`, where the focal length in pixels is
/// `120 / tan(fov / 2)`; native view units convert to world units by
/// [`BATTLE_SCALE`], so a pixel spans `units * 0.01` world units.
pub(super) fn pose(
    origin: &ScreenCenter,
    units: Option<f32>,
    camera: &GlobalTransform,
    projection: &Projection,
) -> Result<Transform> {
    let Projection::Perspective(projection) = projection else {
        bail!("screen mesh requires a perspective battle camera");
    };
    let half = HISTORY_SIZE.as_vec2() * 0.5;
    let origin = match origin {
        ScreenCenter::Fixed(origin) => *origin,
        ScreenCenter::Projected {
            position,
            bounds,
            follow,
        } => {
            let point = viewport_point(
                camera.translation(),
                camera.rotation(),
                projection,
                *position,
            )?
            .clamp(bounds.min, bounds.max);
            half + (point - half) * *follow
        }
    };
    let distance = match units {
        Some(units) => units * 120.0 / (projection.fov * 0.5).tan() * BATTLE_SCALE,
        None => projection.near * 4.0,
    };
    let height = 2.0 * distance * (projection.fov * 0.5).tan();
    let pixels = Vec2::new(height * projection.aspect_ratio, height) / HISTORY_SIZE.as_vec2();
    ensure!(
        origin.is_finite()
            && distance.is_finite()
            && distance > 0.0
            && distance < projection.far
            && pixels.is_finite()
            && pixels.min_element() > 0.0,
        "screen mesh projection is invalid"
    );
    let rotation = camera.rotation();
    let translation = camera.translation()
        + rotation
            * Vec3::new(
                (origin.x - half.x) * pixels.x,
                (half.y - origin.y) * pixels.y,
                -distance,
            );
    ensure!(
        translation.is_finite() && rotation.is_finite() && rotation.is_normalized(),
        "screen mesh camera basis is invalid"
    );
    Ok(Transform {
        translation,
        rotation,
        scale: Vec3::new(pixels.x, pixels.y, pixels.y),
    })
}
