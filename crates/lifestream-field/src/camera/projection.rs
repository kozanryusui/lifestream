//! Custom perspective projection for field rendering.
//!
//! The field view uses two logical spaces:
//!
//! - `320x240` camera-window coordinates drive follow, scroll, and clamp.
//! - `320x224` render projection coordinates derive the perspective field of
//!   view from the camera focal length.
//!
//! The projection keeps logical field pixels uniform. One logical field pixel
//! has the size of one frame pixel, and the window shows the rectangle that
//! [`FieldPerspectiveProjection::view_rect`] states. The camera positioning
//! system writes that rectangle each frame from the window size, so
//! [`CameraProjection::update`] ignores the target size.

use super::{
    FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR, FIELD_CAMERA_DEPTH_PERSPECTIVE_NEAR,
    FIELD_RENDER_VIEWPORT_HEIGHT, FIELD_RENDER_VIEWPORT_WIDTH,
};

use bevy::{
    camera::{CameraProjection, SubCameraView},
    math::Vec3A,
    prelude::*,
};

/// Minimum focal length in logical field pixels used to avoid invalid perspective math.
const FIELD_CAMERA_MIN_FOCAL_LENGTH: f32 = 1.0;

/// Minimum vertical field-of-view angle in radians used to avoid invalid projection math.
const FIELD_CAMERA_MIN_FOV_RADIANS: f32 = 0.0001;

/// Minimum visible rectangle size in logical field pixels used to avoid invalid projection math.
const FIELD_CAMERA_MIN_VIEW_SIZE: f32 = 1.0;

/// Minimum camera-depth distance used to avoid invalid projection math.
const FIELD_CAMERA_MIN_DEPTH_DISTANCE: f32 = 0.0001;

/// Stores the projection used by the field camera entity.
///
/// The projection owns the perspective field of view, the visible rectangle,
/// and logical camera-window offset applied before field content reaches clip
/// space.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component, Default)]
pub struct FieldPerspectiveProjection {
    /// Vertical field-of-view angle in radians derived from the field render height.
    pub fov: f32,
    /// Visible rectangle in logical field pixels, X right and Y up.
    ///
    /// The origin is the center of the `320x224` render view, where the
    /// camera-window center appears. The default is that render view.
    pub view_rect: Rect,
    /// Near plane distance in camera-depth units for reverse-Z depth output.
    pub near: f32,
    /// Far plane distance in camera-depth units for reverse-Z depth output.
    pub far: f32,
    /// Camera-window offset in logical field pixels, X right and Y up.
    ///
    /// The offset moves projected field content before [`Self::view_rect`]
    /// maps it to clip space. Z is unused.
    pub offset: Vec3,
}

impl CameraProjection for FieldPerspectiveProjection {
    fn get_clip_from_view(&self) -> Mat4 {
        // A field point projects to `focal * view / depth + offset` logical
        // pixels from the render view center. The view rectangle then maps to
        // normalized device coordinates `-1..1` on both axes.
        let size = self
            .view_rect
            .size()
            .max(Vec2::splat(FIELD_CAMERA_MIN_VIEW_SIZE));
        let offset = 2.0 * (self.offset.truncate() - self.view_rect.center()) / size;
        let scale = 2.0 * self.focal_length() / size;
        Mat4::from_translation(offset.extend(0.0))
            * perspective_finite_reverse_rh(scale, self.near, self.far)
    }

    fn get_clip_from_view_for_sub(&self, _: &SubCameraView) -> Mat4 {
        self.get_clip_from_view()
    }

    fn update(&mut self, _width: f32, _height: f32) {}

    fn far(&self) -> f32 {
        self.far
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        // The visible rectangle at depth `z` spans `(rect - offset) * z / focal`
        // in view space.
        let focal_length = self.focal_length();
        let min = self.view_rect.min - self.offset.truncate();
        let max = self.view_rect.max - self.offset.truncate();
        let corners = |z: f32| {
            let factor = z.abs() / focal_length;
            [
                Vec3A::new(max.x * factor, min.y * factor, z), // bottom right
                Vec3A::new(max.x * factor, max.y * factor, z), // top right
                Vec3A::new(min.x * factor, max.y * factor, z), // top left
                Vec3A::new(min.x * factor, min.y * factor, z), // bottom left
            ]
        };
        let [a, b, c, d] = corners(z_near);
        let [e, f, g, h] = corners(z_far);
        [a, b, c, d, e, f, g, h]
    }
}

impl FieldPerspectiveProjection {
    /// Creates the field perspective projection from focal length and depth range.
    ///
    /// `focal_length` is in logical field pixels. `near` and `far` are in
    /// camera-depth units and must match the background transformed-depth
    /// conversion used for overlay tiles.
    pub fn new(focal_length: f32, near: f32, far: f32) -> Self {
        Self {
            fov: focal_length_to_fov(focal_length),
            near,
            far,
            ..default()
        }
    }

    /// Sets the field perspective projection from a focal length in logical field pixels.
    pub(crate) fn set_focal_length(&mut self, focal_length: f32) {
        self.fov = focal_length_to_fov(focal_length);
    }

    /// Returns the focal length in logical field pixels that [`Self::fov`] encodes.
    fn focal_length(&self) -> f32 {
        let fov = self.fov.max(FIELD_CAMERA_MIN_FOV_RADIANS);
        FIELD_RENDER_VIEWPORT_HEIGHT / 2.0 / (0.5 * fov).tan()
    }

    /// Sets the field perspective depth range in camera-depth units.
    pub(crate) fn set_depth_range(&mut self, near: f32, far: f32) {
        self.near = near;
        self.far = far;
    }
}

/// Converts a focal length in logical field pixels to a vertical field-of-view angle in radians.
fn focal_length_to_fov(focal_length: f32) -> f32 {
    let focal_length = focal_length.max(FIELD_CAMERA_MIN_FOCAL_LENGTH);
    2.0 * (FIELD_RENDER_VIEWPORT_HEIGHT / (2.0 * focal_length)).atan()
}

/// Builds a finite reverse-Z right-handed perspective projection matrix.
///
/// `scale` is the clip-space X and Y scale at unit depth. Bevy view space looks
/// down negative Z. The returned matrix maps a positive camera-depth distance
/// of `z_near` to renderer depth `1.0` and `z_far` to renderer depth `0.0`,
/// matching the field background depth inversion.
fn perspective_finite_reverse_rh(scale: Vec2, z_near: f32, z_far: f32) -> Mat4 {
    let z_near = z_near.max(FIELD_CAMERA_MIN_DEPTH_DISTANCE);
    let z_far = z_far.max(z_near + FIELD_CAMERA_MIN_DEPTH_DISTANCE);
    let depth_scale = z_near / (z_far - z_near);
    let depth_offset = z_far * depth_scale;

    Mat4::from_cols(
        Vec4::new(scale.x, 0.0, 0.0, 0.0),
        Vec4::new(0.0, scale.y, 0.0, 0.0),
        Vec4::new(0.0, 0.0, depth_scale, -1.0),
        Vec4::new(0.0, 0.0, depth_offset, 0.0),
    )
}

impl Default for FieldPerspectiveProjection {
    fn default() -> Self {
        FieldPerspectiveProjection {
            fov: std::f32::consts::PI / 4.0,
            near: FIELD_CAMERA_DEPTH_PERSPECTIVE_NEAR,
            far: FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR,
            view_rect: Rect::from_center_size(
                Vec2::ZERO,
                Vec2::new(FIELD_RENDER_VIEWPORT_WIDTH, FIELD_RENDER_VIEWPORT_HEIGHT),
            ),
            offset: Vec3::ZERO,
        }
    }
}
