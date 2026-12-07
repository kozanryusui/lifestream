//! Movie camera timeline sampling lives here.
//!
//! The field movie module consumes `.cam` records once at playback
//! start and stores engine-owned keyframes. Runtime sampling uses wall-clock
//! time instead of movie-frame callbacks because field rendering can advance at
//! a different cadence than the video backend.

use super::keyframe::{
    interpolate_position, position_with_focal_length, record_to_keyframe, MovieCameraKeyframe,
};

use crate::camera::field::FieldCameraPosition;

use bevy::math::Vec2;
use lifestream_formats::MovieCamera;

use std::time::Duration;

/// Camera records per second used until the video backend exposes real timing.
const MOVIE_CAMERA_RECORD_RATE: f32 = 15.0;
/// Smallest view turn between two records that marks a cut, as the cosine of 15 degrees.
const CUT_MIN_FORWARD_COS: f32 = 0.965_926;
/// Smallest camera step between two records that can mark a cut, in native field units.
const CUT_MIN_STEP: f32 = 64.0;
/// Factor by which a cut step exceeds both neighbouring steps.
const CUT_STEP_RATIO: f32 = 4.0;

/// Time-driven camera keyframe sequence for field movie playback.
#[derive(Debug)]
pub(crate) struct MovieCameraTimeline {
    /// Converted camera keyframes in movie frame order.
    keyframes: Vec<MovieCameraKeyframe>,
    /// Marks record pairs `(i, i + 1)` that the movie cuts between; sampling
    /// holds record `i` instead of blending into the next shot.
    cuts: Vec<bool>,
    /// Wall-clock duration represented by each camera record.
    frame_duration: Duration,
}

impl MovieCameraTimeline {
    /// Converts movie camera records into engine camera keyframes.
    pub(crate) fn from_camera(camera: MovieCamera) -> Option<Self> {
        let keyframes = camera
            .records
            .into_iter()
            .map(record_to_keyframe)
            .collect::<Vec<_>>();

        if keyframes.is_empty() {
            return None;
        }

        // A cut turns the view sharply, or moves the camera much farther than
        // the steps before and after it (loslake1 records 45, 90, 120 and 144).
        let steps = keyframes
            .windows(2)
            .map(|pair| match (&pair[0].position, &pair[1].position) {
                (Some(start), Some(end)) => Some((
                    start.native_position.distance(end.native_position),
                    start.forward.dot(end.forward),
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
        let distance = |index: Option<usize>| {
            index
                .and_then(|index| steps.get(index))
                .and_then(|step| step.map(|(distance, _)| distance))
                .unwrap_or(0.0)
        };
        let cuts = steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                step.is_some_and(|(step_distance, forward_cos)| {
                    let neighbours = distance(index.checked_sub(1)).max(distance(Some(index + 1)));
                    forward_cos < CUT_MIN_FORWARD_COS
                        || (step_distance > CUT_MIN_STEP
                            && step_distance > CUT_STEP_RATIO * neighbours)
                })
            })
            .collect();

        Some(Self {
            keyframes,
            cuts,
            frame_duration: Duration::from_secs_f32(1.0 / MOVIE_CAMERA_RECORD_RATE),
        })
    }

    /// Returns the duration represented by the camera timeline.
    pub(crate) fn duration(&self) -> Duration {
        let record_count = u32::try_from(self.keyframes.len()).unwrap_or(u32::MAX);
        self.frame_duration.saturating_mul(record_count)
    }

    /// Samples the camera pose at the requested wall-clock time.
    ///
    /// The pose blends the current record into the next one, except across a
    /// cut, where it holds the current record until the next shot starts.
    pub(crate) fn sample(
        &self,
        elapsed: Duration,
        projection_focal_length: f32,
    ) -> Option<FieldCameraPosition> {
        let first = self.keyframes.first()?;
        if self.keyframes.len() == 1 {
            let position = first.position.clone().unwrap_or_default();
            return Some(position_with_focal_length(
                &position,
                projection_focal_length,
            ));
        }

        let frame_seconds = self.frame_duration.as_secs_f32();
        if frame_seconds <= 0.0 {
            let position = first.position.clone().unwrap_or_default();
            return Some(position_with_focal_length(
                &position,
                projection_focal_length,
            ));
        }

        let frame_position = elapsed.as_secs_f32() / frame_seconds;
        let start_index = frame_position.floor() as usize;
        let Some(start) = self.keyframes.get(start_index) else {
            let position = self
                .latest_pose_at_or_before(start_index)
                .cloned()
                .unwrap_or_default();
            return Some(position_with_focal_length(
                &position,
                projection_focal_length,
            ));
        };

        let Some(end) = self.keyframes.get(start_index + 1) else {
            let position = start.position.clone().unwrap_or_else(|| {
                self.latest_pose_at_or_before(start_index)
                    .cloned()
                    .unwrap_or_default()
            });
            return Some(position_with_focal_length(
                &position,
                projection_focal_length,
            ));
        };

        let cut = self.cuts.get(start_index).copied().unwrap_or(false);
        match (start.position.as_ref(), end.position.as_ref()) {
            (Some(start), Some(_)) if cut => {
                Some(position_with_focal_length(start, projection_focal_length))
            }
            (Some(start), Some(end)) => Some(interpolate_position(
                start,
                end,
                frame_position.fract(),
                projection_focal_length,
            )),
            (Some(start), None) => Some(position_with_focal_length(start, projection_focal_length)),
            (None, _) => {
                let position = self
                    .latest_pose_at_or_before(start_index)
                    .cloned()
                    .unwrap_or_default();
                Some(position_with_focal_length(
                    &position,
                    projection_focal_length,
                ))
            }
        }
    }

    /// Returns the focal length update for the current movie camera record.
    pub(crate) fn focal_length_at(&self, elapsed: Duration) -> Option<f32> {
        self.keyframe_at(elapsed)
            .and_then(|keyframe| keyframe.focal_length)
    }

    /// Returns the camera-window center of the current movie camera record in
    /// logical field pixels, Y down.
    ///
    /// The center steps with the records and is not interpolated, because the
    /// screen anchors are whole-pixel offsets.
    pub(crate) fn window_center_at(&self, elapsed: Duration) -> Option<Vec2> {
        self.keyframe_at(elapsed)
            .map(|keyframe| keyframe.window_center)
    }

    /// Reports whether the record at the requested wall-clock time has a usable pose.
    pub(crate) fn pose_usable_at(&self, elapsed: Duration) -> bool {
        self.keyframe_at(elapsed)
            .is_some_and(|keyframe| keyframe.position.is_some())
    }

    /// Returns the record at the requested wall-clock time, or the last record
    /// after the timeline ends.
    fn keyframe_at(&self, elapsed: Duration) -> Option<&MovieCameraKeyframe> {
        let frame_seconds = self.frame_duration.as_secs_f32();
        if frame_seconds <= 0.0 {
            return self.keyframes.first();
        }

        let index = (elapsed.as_secs_f32() / frame_seconds).floor() as usize;
        self.keyframes.get(index).or_else(|| self.keyframes.last())
    }

    /// Returns the latest usable movie camera pose at or before the requested record.
    ///
    /// Zero-matrix records in files such as `opening.cam` produce no usable
    /// Bevy camera pose. Until the packet stream reaches an invertible matrix,
    /// sampling applies the default movie-camera pose instead of keeping the
    /// normal field camera active.
    fn latest_pose_at_or_before(&self, index: usize) -> Option<&FieldCameraPosition> {
        let mut remaining = self.keyframes.len().min(index.saturating_add(1));
        while remaining > 0 {
            remaining -= 1;
            if let Some(keyframe) = self.keyframes.get(remaining) {
                if let Some(position) = keyframe.position.as_ref() {
                    return Some(position);
                }
            }
        }

        None
    }
}
