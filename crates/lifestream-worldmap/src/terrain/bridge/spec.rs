//! Defines the three surface bridge meshes and their sway pivots.
//!
//! Each bridge affects twelve consecutive source vertices. Their source order
//! does not matter because the geometry update transforms each vertex separately.

use bevy::prelude::*;
use lifestream_fixed::Angle;

/// Number of consecutive source vertices displaced on each bridge.
pub(super) const BRIDGE_VERTEX_COUNT: usize = 12;
/// Radians per native yaw unit, with `0x1000` units in a turn.
const YAW_UNIT: f32 = Angle::RADIANS_PER_UNIT;

/// Describes a surface bridge mesh and the vertices moved by its oscillator.
pub(super) struct BridgeSpec {
    /// Canonical X/Z mesh coordinate within the surface grid.
    pub(super) coordinate: IVec2,
    /// Mesh-local X/Z sway pivot in world units.
    pub(super) center: Vec2,
    /// Rotation around the world Y axis in radians.
    pub(super) yaw: f32,
    /// First of [`BRIDGE_VERTEX_COUNT`] consecutive source vertex indices.
    pub(super) first_vertex: usize,
}

/// Surface bridges in persistent amplitude order.
pub(super) const SPECS: [BridgeSpec; 3] = [
    BridgeSpec {
        coordinate: IVec2::new(5, 18),
        center: Vec2::new(5220.0, 4250.0),
        yaw: 400.0 * YAW_UNIT,
        first_vertex: 85,
    },
    BridgeSpec {
        coordinate: IVec2::new(4, 17),
        center: Vec2::new(4011.0, 3005.0),
        yaw: 1000.0 * YAW_UNIT,
        first_vertex: 93,
    },
    BridgeSpec {
        coordinate: IVec2::new(4, 14),
        center: Vec2::new(3731.0, 3742.0),
        yaw: 100.0 * YAW_UNIT,
        first_vertex: 95,
    },
];
