//! Projects terrain using a logical viewport independent of window resolution.
//!
//! The scene camera owns this projection. Its vertical center can move without
//! changing the physical camera or the geometry used for movement queries.

use bevy::{
    camera::{CameraProjection, SubCameraView},
    math::{proj, Vec3A},
    prelude::*,
};
use std::f32::consts::PI;

/// Height of the native logical world viewport in pixels.
const LOGICAL_HEIGHT: f32 = 240.0;
/// Half-height of the native logical world viewport in pixels.
const LOGICAL_HALF_HEIGHT: f32 = LOGICAL_HEIGHT / 2.0;
/// Near plane in world units.
const NEAR_DISTANCE: f32 = 10.0;
/// Minimum separation between the near and far planes in world units.
const MIN_DEPTH_RANGE: f32 = 1.0;

/// Adapts a perspective camera to native focal length and screen-center offsets.
#[derive(Debug, Clone, Reflect)]
pub(crate) struct WorldProjection {
    /// Perspective settings in Bevy axes and world distance units.
    perspective: PerspectiveProjection,
    /// Projection-center displacement in logical pixels from the viewport midpoint.
    offset: Vec2,
}

impl WorldProjection {
    /// Builds a projection from the world camera's finite positive focal length and logical offset.
    /// The offset is finite in logical viewport pixels.
    pub fn new(focal: f32, offset: Vec2) -> Self {
        Self {
            perspective: PerspectiveProjection {
                fov: 2.0 * (LOGICAL_HALF_HEIGHT / focal).atan(),
                aspect_ratio: 4.0 / 3.0,
                near: NEAR_DISTANCE,
                far: 65536.0,
                near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -NEAR_DISTANCE),
            },
            offset,
        }
    }

    /// Returns the logical viewport width and horizontal projection-center offset.
    pub(crate) fn horizontal_view(&self) -> (f32, f32) {
        (
            LOGICAL_HEIGHT * self.perspective.aspect_ratio,
            self.offset.x,
        )
    }

    /// Returns a finite reverse-depth projection or identity when settings are invalid.
    fn finite_projection(&self) -> Mat4 {
        let settings = &self.perspective;
        if !settings.fov.is_finite()
            || settings.fov <= 0.0
            || settings.fov >= PI
            || !settings.aspect_ratio.is_finite()
            || settings.aspect_ratio <= 0.0
            || !settings.near.is_finite()
            || settings.near <= 0.0
            || !settings.far.is_finite()
            || settings.far <= settings.near
        {
            return Mat4::IDENTITY;
        }
        // Reversing near/far gives Bevy's reverse depth with a finite far plane.
        proj::perspective(
            settings.fov,
            settings.aspect_ratio,
            settings.far,
            settings.near,
        )
    }

    /// Fits the finite view frustum inside radial terrain coverage in world units.
    /// Call after updating viewport dimensions; off-center and wide views shorten depth.
    /// The far plane remains beyond the near plane when coverage is too small.
    pub(crate) fn visible_distance(&mut self, distance: f32) {
        let tangent = (self.perspective.fov * 0.5).tan();
        let x =
            tangent * (self.perspective.aspect_ratio + self.offset.x.abs() / LOGICAL_HALF_HEIGHT);
        let y = tangent * (1.0 + self.offset.y.abs() / LOGICAL_HALF_HEIGHT);
        let far = distance / Vec3::new(x, y, 1.0).length();
        let minimum = self.perspective.near + MIN_DEPTH_RANGE;
        self.perspective.far = if far.is_finite() {
            far.max(minimum)
        } else {
            minimum
        };
    }
}

impl CameraProjection for WorldProjection {
    /// Projects Bevy negative-Z view space, including the native center offset.
    fn get_clip_from_view(&self) -> Mat4 {
        let (width, _) = self.horizontal_view();
        let shift = Vec3::new(
            2.0 * self.offset.x / width,
            -2.0 * self.offset.y / LOGICAL_HEIGHT,
            0.0,
        );
        let finite = self.finite_projection();
        Mat4::from_translation(shift) * finite
    }

    /// Projects a sub-view with the same logical center displacement.
    fn get_clip_from_view_for_sub(&self, sub: &SubCameraView) -> Mat4 {
        let scale = sub.full_size.as_vec2() / sub.size.as_vec2();
        let (width, _) = self.horizontal_view();
        let shift = Vec3::new(
            2.0 * self.offset.x / width * scale.x,
            -2.0 * self.offset.y / LOGICAL_HEIGHT * scale.y,
            0.0,
        );
        let mut projection = self.perspective.get_clip_from_view_for_sub(sub);
        let finite = self.finite_projection();
        projection.z_axis.z = finite.z_axis.z;
        projection.w_axis.z = finite.w_axis.z;
        Mat4::from_translation(shift) * projection
    }

    /// Updates aspect ratio when Bevy changes the render target size.
    fn update(&mut self, width: f32, height: f32) {
        if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
            self.perspective.update(width, height);
        }
    }

    /// Supplies the culling distance in world units.
    fn far(&self) -> f32 {
        self.perspective.far
    }

    /// Computes shifted frustum corners for Bevy visibility consumers.
    fn get_frustum_corners(&self, near: f32, far: f32) -> [Vec3A; 8] {
        let inverse = self.get_clip_from_view().inverse();
        let mut corners = [Vec3A::ZERO; 8];
        for (out, (depth, x, y)) in
            corners
                .iter_mut()
                .zip([near, far].into_iter().flat_map(|depth| {
                    [
                        (depth, 1.0, -1.0),
                        (depth, 1.0, 1.0),
                        (depth, -1.0, 1.0),
                        (depth, -1.0, -1.0),
                    ]
                }))
        {
            let ray = inverse.project_point3(Vec3::new(x, y, 1.0));
            if ray.z != 0.0 {
                *out = Vec3A::from(ray * (depth / ray.z));
            }
        }
        corners
    }
}
