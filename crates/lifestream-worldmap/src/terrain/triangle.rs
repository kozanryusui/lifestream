//! Solves triangle heights without quantizing intermediate plane normals.
//!
//! Edge tests include floor boundaries. Back faces and degenerate X/Z
//! projections remain renderable but do not supply a ground height.

use super::TerrainMesh;

use bevy::{math::DVec3, prelude::*};

impl TerrainMesh {
    /// Samples a face at a mesh-local X/Z position in world units.
    pub(crate) fn sample_face(&self, face: usize, point: Vec2) -> Option<(f32, Vec3)> {
        let indices = &self.faces.get(face)?.vertices;
        let [a, b, c] = indices
            .map(|index| self.positions.get(usize::from(index)))
            .map(|point| point.cloned());
        let [a, b, c] = [a?, b?, c?];
        let edge = |start: Vec3, end: Vec3| {
            (f64::from(end.x) - f64::from(start.x)) * (f64::from(point.y) - f64::from(start.z))
                - (f64::from(end.z) - f64::from(start.z))
                    * (f64::from(point.x) - f64::from(start.x))
        };
        let signs = [edge(a, b), edge(b, c), edge(c, a)];
        if signs.iter().any(|s| *s < 0.0) {
            return None;
        }
        let a = a.as_dvec3();
        let normal = (b.as_dvec3() - a).cross(c.as_dvec3() - a);
        if normal.y >= 0.0 {
            return None;
        }
        let offset = DVec3::new(f64::from(point.x) - a.x, 0.0, f64::from(point.y) - a.z);
        let height = a.y - normal.dot(offset) / normal.y;
        // Source faces wind clockwise in world axes; their outward floor normal points up.
        Some((height as f32, -normal.normalize().as_vec3()))
    }
}
