//! Movie camera keyframe conversion helpers live here.
//!
//! `.cam` records use raw camera matrix, translation, screen anchor and a
//! focal update sentinel. This module converts those records to engine-owned
//! keyframes and interpolates their pose fields for the runtime timeline.

use crate::camera::field::FieldCameraPosition;

use bevy::prelude::*;
use lifestream_formats::MovieCameraRecord;

/// Engine-owned movie camera keyframe.
#[derive(Clone, Debug)]
pub(super) struct MovieCameraKeyframe {
    /// Field camera pose in Bevy field world coordinates when the record matrix is usable.
    ///
    /// Movie camera files can contain zero-matrix records. A missing pose
    /// keeps the previous usable camera pose during timeline sampling.
    pub(super) position: Option<FieldCameraPosition>,
    /// Projection focal length update in logical field pixels.
    ///
    /// A missing value comes from raw `.cam` focal value `0`, which preserves
    /// the active renderer projection.
    pub(super) focal_length: Option<f32>,
    /// Camera-window center in logical field pixels, Y down.
    ///
    /// The record's screen anchor `(x, y)` gives the center `(x, -y)`: a
    /// positive X anchor draws the models further left, a positive Y anchor
    /// further down.
    pub(super) window_center: Vec2,
}

/// Converts a movie camera record into an engine-owned keyframe.
pub(super) fn record_to_keyframe(record: MovieCameraRecord) -> MovieCameraKeyframe {
    let focal_length = if record.focal_length == 0 {
        None
    } else {
        Some(record.focal_length as f32)
    };

    MovieCameraKeyframe {
        position: FieldCameraPosition::try_from_native_camera_record(
            Vec3::new(
                record.axis_x.x as f32,
                record.axis_x.y as f32,
                record.axis_x.z as f32,
            ),
            Vec3::new(
                record.axis_y.x as f32,
                record.axis_y.y as f32,
                record.axis_y.z as f32,
            ),
            Vec3::new(
                record.axis_z.x as f32,
                record.axis_z.y as f32,
                record.axis_z.z as f32,
            ),
            Vec3::new(
                record.position.x as f32,
                record.position.y as f32,
                record.position.z as f32,
            ),
            focal_length.unwrap_or(0.0),
        ),
        focal_length,
        window_center: Vec2::new(f32::from(record.screen_x), -f32::from(record.screen_y)),
    }
}

/// Interpolates two movie camera poses.
pub(super) fn interpolate_position(
    start: &FieldCameraPosition,
    end: &FieldCameraPosition,
    progress: f32,
    projection_focal_length: f32,
) -> FieldCameraPosition {
    let progress = progress.clamp(0.0, 1.0);
    let position = start.position.lerp(end.position, progress);
    let forward = match start.forward.lerp(end.forward, progress).try_normalize() {
        Some(forward) => forward,
        None => start.forward,
    };
    let up = match start.up.lerp(end.up, progress).try_normalize() {
        Some(up) => up,
        None => start.up,
    };

    FieldCameraPosition::from_bevy_pose(
        position,
        start.native_position.lerp(end.native_position, progress),
        forward,
        up,
        projection_focal_length,
    )
}

/// Returns a camera position with the active projection focal length applied.
pub(super) fn position_with_focal_length(
    position: &FieldCameraPosition,
    projection_focal_length: f32,
) -> FieldCameraPosition {
    let mut position = position.clone();
    position.zoom = projection_focal_length;
    position.fov = FieldCameraPosition::fov_from_focal_length(projection_focal_length);
    position
}
