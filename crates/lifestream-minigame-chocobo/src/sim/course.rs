//! Provides the waypoint queries of the race simulation.
//!
//! The simulation keeps its own copy of the waypoints because camera presets
//! fire once: the runner that reaches a preset clears it on its waypoint and
//! both neighbors.

use super::math::shr;
use lifestream_fixed::vector;

use bevy::math::IVec3;
use lifestream_formats::minigame::chocobo::{ChocoboCourse, Waypoint, WaypointLanes};

/// Lane value of the left course edge in [`Course::point`].
pub(crate) const LANE_SPAN: i32 = 0x100;

/// Holds the waypoints and lanes of the race course.
pub(crate) struct Course {
    /// Waypoints in course order; camera presets clear when they fire.
    pub waypoints: Vec<Waypoint>,
    /// Lane records per waypoint.
    pub lanes: Vec<WaypointLanes>,
}

impl Course {
    /// Copies the waypoint data of a parsed course.
    pub(crate) fn new(course: &ChocoboCourse) -> Self {
        Self {
            waypoints: course.waypoints.clone(),
            lanes: course.lanes.clone(),
        }
    }

    /// Returns the waypoint count.
    pub(crate) fn len(&self) -> i32 {
        self.waypoints.len() as i32
    }

    /// Wraps a waypoint index into the course.
    pub(crate) fn wrap(&self, index: i32) -> i32 {
        index.rem_euclid(self.len().max(1))
    }

    /// Returns a waypoint by wrapped index.
    pub(crate) fn waypoint(&self, index: i32) -> Option<&Waypoint> {
        self.waypoints.get(self.wrap(index) as usize)
    }

    /// Returns the left edge point of a waypoint.
    pub(crate) fn left(&self, index: i32) -> IVec3 {
        self.waypoint(index)
            .map(|waypoint| to_vec(waypoint.left))
            .unwrap_or(IVec3::ZERO)
    }

    /// Returns the right edge point of a waypoint.
    pub(crate) fn right(&self, index: i32) -> IVec3 {
        self.waypoint(index)
            .map(|waypoint| to_vec(waypoint.right))
            .unwrap_or(IVec3::ZERO)
    }

    /// Returns the point at `lane` across a waypoint: `0` is the right edge
    /// and [`LANE_SPAN`] the left edge.
    pub(crate) fn point(&self, index: i32, lane: i32) -> IVec3 {
        let left = self.left(index);
        let right = self.right(index);
        let other = LANE_SPAN - lane;
        IVec3::new(
            shr(left.x * lane + right.x * other, 8),
            shr(left.y * lane + right.y * other, 8),
            shr(left.z * lane + right.z * other, 8),
        )
    }

    /// Returns the vertical component of `edge × offset` on the horizontal
    /// plane of a waypoint: negative before the waypoint, otherwise past it.
    pub(crate) fn side(&self, index: i32, position: IVec3) -> i32 {
        let left = self.left(index);
        let right = self.right(index);
        let edge = IVec3::new(right.x - left.x, 0, right.z - left.z);
        let offset = IVec3::new(position.x - left.x, 0, position.z - left.z);
        vector::cross_f32(edge, offset).y
    }

    /// Returns the course height under `position` on the plane through the
    /// left edges of waypoints `from` and `to` and the right edge of `to`.
    ///
    /// `fallback` is used when the plane is vertical.
    pub(crate) fn height(&self, from: i32, to: i32, position: IVec3, fallback: i32) -> i32 {
        let next_left = self.left(to);
        let across = self.right(to) - next_left;
        let along = next_left - self.left(from);
        let normal = vector::cross_f32(along, across);
        if normal.y == 0 {
            return fallback;
        }
        let origin = self.left(from);
        ((origin.x - position.x) * normal.x
            + (origin.z - position.z) * normal.z
            + normal.y * origin.y)
            .wrapping_div(normal.y)
    }

    /// Returns the preferred lane of an intelligence class at a waypoint.
    pub(crate) fn preferred_lane(&self, index: i32, class: usize) -> i32 {
        self.lanes
            .get(self.wrap(index) as usize)
            .and_then(|lanes| lanes.lane.get(class))
            .map(|lane| i32::from(*lane))
            .unwrap_or(LANE_SPAN / 2)
    }

    /// Returns the speed modifier of an intelligence class at a waypoint in 1/1024.
    pub(crate) fn speed_modifier(&self, index: i32, class: usize) -> i32 {
        self.lanes
            .get(self.wrap(index) as usize)
            .and_then(|lanes| lanes.speed.get(class))
            .map(|speed| i32::from(*speed))
            .unwrap_or(0)
    }
}

/// Converts a course point to a vector.
fn to_vec(point: [i16; 3]) -> IVec3 {
    IVec3::new(
        i32::from(point[0]),
        i32::from(point[1]),
        i32::from(point[2]),
    )
}
