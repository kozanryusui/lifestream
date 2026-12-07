//! Places points on the track and builds the camera view.
//!
//! The track is two rails of points and a rotation per point. A track
//! position is a 16.16 value: the point index in the high half and the
//! fraction toward the next point in the low half.
//!
//! # Coordinate space
//!
//! Positions use PSX world units with Y pointing down. The view axes are X
//! right, Y down and Z forward; screen positions are 640 by 480 pixels with
//! the origin at the top-left corner.

use super::math::rotation;
use lifestream_fixed::{vector, Angle, Q12Vec3};

use bevy::math::{IVec3, Mat3, Vec2, Vec3};
use lifestream_formats::minigame::coaster::CoasterData;

/// Screen center in 640 by 480 pixels.
const SCREEN_CENTER: Vec2 = Vec2::new(320.0, 240.0);
/// Vertical focal length in 640 by 480 pixels: `240 / tan(45 / 2 degrees)`.
const FOCAL_Y: f32 = 579.411_25;
/// Horizontal focal length: the projection scales X by the aspect `3/4`, so
/// `0.75 * 320 / tan(45 / 2 degrees)`.
const FOCAL_X: f32 = 579.411_25;

/// Holds a point on the track and its rotation.
pub(crate) struct TrackPoint {
    /// Position in world units.
    pub position: IVec3,
    /// Rotation angles X, Y and Z as the ride stores them for models.
    pub rotation: [i32; 3],
}

/// Returns the point at a track position, `offset` units along the track
/// normal from the rail midpoint.
///
/// The normal is the cross product of the midpoint step to the next point
/// and the vector from rail 0 to rail 1; it points down on a level track.
pub(crate) fn track_point(data: &CoasterData, position: u32, offset: i32) -> TrackPoint {
    let index = (position >> 16) as usize;
    let fraction = (position & 0xffff) as i32;
    let point = |list: &[[i16; 3]], index: usize| {
        let [x, y, z] = list.get(index).or(list.last()).copied().unwrap_or([0; 3]);
        IVec3::new(i32::from(x), i32::from(y), i32::from(z))
    };
    let rotation0 = point(&data.rotations, index);
    let rotation1 = point(&data.rotations, index + 1);
    let delta_x = Angle(rotation1.x - rotation0.x).wrap_half().0;
    let delta_y = Angle(rotation1.y - rotation0.y).wrap_half().0;
    let delta_z = Angle(rotation1.z - rotation0.z).wrap_half().0;
    // The Y angle interpolates like X and Z, so the yaw turns smoothly between
    // points instead of stepping at every point.
    let rotation = [
        rotation0.x + ((fraction * delta_x) >> 16),
        -(rotation0.y + ((fraction * delta_y) >> 16)),
        rotation0.z + ((fraction * delta_z) >> 16),
    ]
    .map(|angle| i32::from(angle as i16));

    let rail = |rail: usize| {
        let list = &data.rails[rail];
        let start = point(list, index);
        let end = point(list, index + 1);
        (
            start + ((end - start) * fraction).map(|value| value >> 16),
            start,
            end,
        )
    };
    let (a, a0, a1) = rail(0);
    let (b, b0, b1) = rail(1);
    let middle = (a + b).map(|value| value >> 1);
    let forward = (a1 + b1).map(|value| value >> 1) - (a0 + b0).map(|value| value >> 1);
    let normal = vector::normalize_f32(vector::cross_f32(forward, b - a));
    let middle = middle.map(|value| i32::from(value as i16));
    TrackPoint {
        position: middle + Q12Vec3(normal).scale(offset),
        rotation,
    }
}

/// Holds the camera of a tick.
#[derive(Debug, Clone)]
pub(crate) struct View {
    /// Camera position in world units.
    pub position: IVec3,
    /// World-to-view rotation; its rows are the right, down and forward axes.
    pub rotation: Mat3,
}

impl Default for View {
    /// Creates a view at the origin without rotation.
    fn default() -> Self {
        Self {
            position: IVec3::ZERO,
            rotation: Mat3::IDENTITY,
        }
    }
}

impl View {
    /// Builds the view of a camera point.
    ///
    /// The ride builds the view from the negated track rotation in
    /// row-vector mode, which turns Y first, then X, then Z; that is the
    /// inverse of the model rotation of the track rotation, so the gun
    /// keeps its place in the view.
    pub(crate) fn new(point: &TrackPoint) -> Self {
        Self {
            position: point.position,
            rotation: rotation(point.rotation).transpose(),
        }
    }

    /// Returns a world point in view axes.
    pub(crate) fn to_view(&self, point: Vec3) -> Vec3 {
        self.rotation * (point - self.position.as_vec3())
    }

    /// Projects a view point to 640 by 480 screen pixels; the depth must
    /// not be zero.
    pub(crate) fn screen(view: Vec3) -> Vec2 {
        Vec2::new(
            SCREEN_CENTER.x + FOCAL_X * view.x / view.z,
            SCREEN_CENTER.y + FOCAL_Y * view.y / view.z,
        )
    }
}
