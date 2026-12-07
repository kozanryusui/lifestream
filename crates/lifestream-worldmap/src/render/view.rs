//! Stores world presentation coordinates and bends CPU-positioned scene effects.
//!
//! A view is a presentation snapshot. The terrain and model materials read its
//! curvature cutoff, and shadow and effect placement read its drop, while
//! placement and actor positions remain unmodified in simulation.

use crate::coordinates::{self, NearbyImage};

use bevy::{camera::primitives::Aabb, prelude::*};

/// World distance units per curvature cutoff unit.
const CURVATURE_DISTANCE_QUARTER: f32 = 4.0;

/// Holds focus and curvature inputs for a terrain presentation frame.
///
/// # Curvature
///
/// A point drops by `(d / s)^2` world units, where `d` is its distance in
/// quarter units past the cutoff and `s` the curvature scale
/// ([`curvature_scale`](super::curvature_scale)). The distance is the horizontal distance from
/// the focus plus the horizontal distance of the camera from the focus, so a
/// camera turn does not change the drop. The drop applies only where `d` is
/// positive. The terrain and model materials bend each vertex; shadows and
/// effects move as a whole by the drop at their position.
///
/// The original bends by camera depth and screen column instead. Points then
/// sink as the camera turns them toward the screen center, which the wide
/// screen and the extended drawing range make visible.
#[derive(Clone, PartialEq)]
pub(crate) struct WorldRenderView {
    /// World focus used as the display origin and wrapped-neighborhood center.
    pub focus: Vec3,
    /// Camera origin relative to focus in world axes and units.
    pub camera_origin: Vec3,
    /// View transform from focus-relative world axes into Bevy view space.
    view_from_world: Mat4,
    /// Curvature cutoff in quarter-distance units; absence displays flat geometry.
    pub(crate) cutoff: Option<f32>,
    /// Curvature scale in quarter-distance units; positive.
    pub(crate) scale: f32,
}

impl WorldRenderView {
    /// Stores the display focus, camera, curvature cutoff and curvature scale.
    ///
    /// Callers supply the rigid world camera transform, a finite nonnegative
    /// curvature cutoff and a positive curvature scale.
    pub fn new(focus: Vec3, camera: &Transform, cutoff: Option<f32>, scale: f32) -> Self {
        Self {
            focus,
            camera_origin: camera.translation,
            view_from_world: camera.to_matrix().inverse(),
            cutoff,
            scale,
        }
    }

    /// Places a canonical mesh origin near the focus in world relative units.
    pub(crate) fn mesh_origin(&self, canonical: IVec2) -> Vec3 {
        let position = Vec3::new(
            (canonical.x * coordinates::MESH_EXTENT) as f32,
            0.0,
            (canonical.y * coordinates::MESH_EXTENT) as f32,
        );
        let delta = coordinates::displacement(&self.focus, &position, NearbyImage::Display);
        Vec3::new(delta.x, -self.focus.y, delta.y)
    }

    /// Returns the curvature drop in world units at a focus-relative position.
    ///
    /// The drop matches the terrain bend at the same point, so shadows and
    /// effects stay on the curved ground.
    pub(crate) fn drop(&self, position: Vec3) -> f32 {
        let Some(cutoff) = self.cutoff else {
            return 0.0;
        };
        let distance = position.xz().length() + self.camera_origin.xz().length();
        let drop = curvature_drop(distance, cutoff, self.scale);
        if drop.is_finite() {
            drop
        } else {
            0.0
        }
    }

    /// Returns the camera depth in world units of a focus-relative position.
    ///
    /// The depth grows away from the camera along the view direction.
    pub(crate) fn depth(&self, position: Vec3) -> f32 {
        -(self.view_from_world * position.extend(1.0)).z
    }

    /// Converts a focus-relative effect position to its curved display position.
    pub(crate) fn vertex(&self, position: Vec3) -> Vec3 {
        position - Vec3::Y * self.drop(position)
    }

    /// Bounds a terrain mesh after curvature in its placement's local coordinates.
    ///
    /// The drop grows with the horizontal distance, so the farthest box corner
    /// bounds the shader's drop of every vertex.
    pub(crate) fn terrain_bounds(&self, bounds: &Aabb, origin: Vec3) -> Aabb {
        let lower = bounds.min();
        let upper = bounds.max();
        let Some(cutoff) = self.cutoff else {
            return Aabb::from_min_max(Vec3::from(lower), Vec3::from(upper));
        };
        let mut farthest = 0.0_f32;
        for x in [lower.x, upper.x] {
            for z in [lower.z, upper.z] {
                farthest = farthest.max((origin.xz() + Vec2::new(x, z)).length());
            }
        }
        let drop = curvature_drop(
            farthest + self.camera_origin.xz().length(),
            cutoff,
            self.scale,
        );
        let drop = if drop.is_finite() { drop } else { 0.0 };
        Aabb::from_min_max(
            Vec3::new(lower.x, lower.y - drop, lower.z),
            Vec3::new(upper.x, upper.y, upper.z),
        )
    }
}

/// Returns the curvature drop in world units at a horizontal `distance` in world units.
///
/// `cutoff` and `scale` are in quarter-distance units; the drop is zero up to
/// `4 * cutoff`.
fn curvature_drop(distance: f32, cutoff: f32, scale: f32) -> f32 {
    let d = (distance.round() / CURVATURE_DISTANCE_QUARTER).floor() - cutoff;
    if d > 0.0 {
        (d / scale).powi(2)
    } else {
        0.0
    }
}
