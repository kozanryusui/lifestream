//! Follows the course paths.
//!
//! A path time advances in 16.16 fixed point: the high 16 bits select the
//! point and the low 16 bits interpolate to the next point. Followers add the
//! sampled point to an origin. The sampled X is mirrored.

use bevy::math::IVec3;
use lifestream_formats::minigame::bike::BikePath;

/// Holds the points of a path and the progress along it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PathFollow {
    /// Path points in world units.
    points: Vec<[i16; 3]>,
    /// Path time in 16.16 points.
    time: i32,
    /// Last valid path time: `(points - 1) * 0x10000 - 1`.
    end: i32,
    /// Path time advance per frame.
    speed: i32,
    /// Lateral origin of the follower in 1/256 world units.
    origin_x: i32,
    /// Distance origin of the follower in 1/65536 slices.
    origin_z: i32,
}

impl PathFollow {
    /// Starts a path at time `0` with the origin at the road center.
    ///
    /// A missing path holds no points and ends at once.
    pub(crate) fn new(paths: &[BikePath], path: usize, speed: i32) -> Self {
        let points = paths
            .get(path)
            .map_or_else(Vec::new, |path| path.points.clone());
        let count = points.len().max(1) as i32;
        Self {
            points,
            time: 0,
            end: (count - 1) * 0x10000 - 1,
            speed,
            origin_x: 0,
            origin_z: 0,
        }
    }

    /// Returns the follower with an origin in road coordinates.
    ///
    /// `x` is in 1/256 world units and `z` in 1/65536 slices.
    pub(crate) fn with_origin(mut self, x: i32, z: i32) -> Self {
        self.origin_x = x;
        self.origin_z = z;
        self
    }

    /// Returns whether the path time passed its end.
    pub(crate) fn finished(&self) -> bool {
        self.time > self.end
    }

    /// Returns the interpolated point at the current time plus `ahead`, with X mirrored.
    ///
    /// Times past the last point clamp to the last segment.
    pub(crate) fn sample(&self, ahead: i32) -> IVec3 {
        let time = self.time + ahead;
        let last = self.points.len().saturating_sub(2);
        let index = ((time >> 16).max(0) as usize).min(last);
        let fraction = time & 0xffff;
        let point = |index: usize| {
            self.points.get(index).map_or(IVec3::ZERO, |p| {
                IVec3::new(p[0].into(), p[1].into(), p[2].into())
            })
        };
        let from = point(index);
        let to = point(index + 1);
        let delta = (((to - from).as_i64vec3() * i64::from(fraction)) >> 16i32).as_ivec3();
        IVec3::new(-delta.x - from.x, from.y + delta.y, from.z + delta.z)
    }

    /// Returns the point at the current time and advances the time by a frame.
    pub(crate) fn tick(&mut self) -> IVec3 {
        let point = self.sample(0);
        self.time += self.speed;
        point
    }

    /// Moves road coordinates to the current point, advances by a frame and
    /// returns the point.
    ///
    /// `x` is in 1/256 world units and `z` in 1/65536 slices; a path unit is
    /// `0x80` of both.
    pub(crate) fn drive(&mut self, x: &mut i32, z: &mut i32) -> IVec3 {
        let point = self.tick();
        *x = point.x * 0x80 + self.origin_x;
        *z = point.z * 0x80 + self.origin_z;
        point
    }
}
