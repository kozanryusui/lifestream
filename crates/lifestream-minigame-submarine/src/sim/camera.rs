//! Places the submarine camera.
//!
//! The camera keeps angle offsets relative to the submarine, a distance
//! behind it and a focal length. Presets set targets; a transition eases the
//! offsets, distance and focal length toward them. The view matrix is
//! `Rz * Rx * Ry` of the negated offsets, follow angles and tilt; points map
//! to view axes as `M * position - M * player + (0, 0, distance)`.
//!
//! # Coordinate space
//!
//! View axes point right, down and forward. Distances are world units;
//! angles use `0x1000` units per turn.

use super::{
    math::{self, Matrix, IDENTITY},
    SubmarineSim,
};
use crate::{data, tables::CameraPreset};
use lifestream_fixed::{Angle, Q12};

/// Preset index of the rear view.
const REAR_PRESET: usize = 4;
/// Transition step per tick of a preset change: 16 ticks.
const PRESET_STEP: i32 = 0x100;
/// Transition step per tick of the start swing: 128 ticks.
const START_STEP: i32 = 0x20;
/// Transition step per tick of the end swing: 256 ticks.
const END_STEP: i32 = 0x10;
/// End swing: camera pitch offset, distance and focal length.
const END_VIEW: (i16, i32, i32) = (-0x200, 0x2800, 0x200);

/// Holds the values a camera preset sets at once.
#[derive(Debug, Clone, Default)]
pub(crate) struct PresetValues {
    /// Whether the camera follows the submarine tilt.
    pub follow_tilt: bool,
    /// Whether the camera looks backwards.
    pub rear: bool,
    /// Sideways torpedo tube offset in world units.
    pub tube_side: i32,
    /// Upward torpedo tube offset in world units.
    pub tube_up: i32,
    /// Lock-on range in world units.
    pub lock_range: i32,
    /// Sonar pulse width in world units.
    pub pulse_width: i32,
    /// Sonar pulse growth per tick in world units.
    pub pulse_speed: i32,
}

impl PresetValues {
    /// Returns the values of a preset.
    fn of(preset: &CameraPreset) -> Self {
        Self {
            follow_tilt: preset.follow_tilt != 0,
            rear: preset.rear != 0,
            tube_side: preset.tube_side,
            tube_up: preset.tube_up,
            lock_range: preset.lock_range,
            pulse_width: preset.pulse_width,
            pulse_speed: preset.pulse_speed,
        }
    }
}

/// Holds a camera transition.
#[derive(Debug, Clone, Default)]
pub(crate) struct Transition {
    /// Start angle offsets.
    pub start: [i16; 3],
    /// Angle offsets at the end.
    pub target: [i16; 3],
    /// Angle change over the transition.
    pub delta: [i16; 3],
    /// Distance at the start, at the end and its change.
    pub distance: [i32; 3],
    /// Focal length at the start, at the end and its change.
    pub focal: [i32; 3],
    /// Progress in Q12, `0..0x1000`.
    pub progress: i32,
    /// Progress per tick.
    pub step: i32,
    /// Whether the transition runs.
    pub active: bool,
}

/// Holds the camera.
#[derive(Debug, Clone)]
pub(crate) struct Camera {
    /// Angle offsets: pitch, yaw, roll.
    pub offsets: [i16; 3],
    /// Distance behind the submarine in world units.
    pub distance: i32,
    /// Focal length in pixels.
    pub focal_length: i32,
    /// Selected preset `0..=3`.
    pub preset: usize,
    /// Whether the rear view is on.
    pub rear_view: bool,
    /// Values of the active preset.
    pub preset_values: PresetValues,
    /// Running transition.
    pub transition: Transition,
    /// View rotation.
    pub matrix: Matrix,
    /// View translation in world units.
    pub translation: [i32; 3],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            offsets: [0; 3],
            distance: 0,
            focal_length: data::INITIAL_FOCAL_LENGTH,
            preset: 0,
            rear_view: false,
            preset_values: PresetValues::default(),
            transition: Transition::default(),
            matrix: IDENTITY,
            translation: [0; 3],
        }
    }
}

/// Returns `(target & 0xfff) - (current & 0xfff)` wrapped into `-0x800..=0x800`.
fn turn_between(current: i32, target: i32) -> i32 {
    Angle(((target + 0x1000) & 0xfff) - ((current + 0x1000) & 0xfff))
        .wrap_half()
        .0
}

impl SubmarineSim {
    /// Starts the camera of the player start: the preset values and a swing
    /// from behind and above into the preset.
    pub(crate) fn start_camera(&mut self, preset: usize) {
        let Some(values) = data::CAMERA_PRESETS.get(preset) else {
            return;
        };
        let camera = &mut self.camera;
        camera.preset = preset;
        camera.rear_view = false;
        camera.offsets = values.angles.map(|angle| angle as i16);
        camera.distance = values.distance;
        camera.focal_length = values.focal_length;
        camera.preset_values = PresetValues::of(values);
        camera.transition = Transition {
            start: [
                camera.offsets[0].wrapping_sub(0x200),
                camera.offsets[1],
                camera.offsets[2],
            ],
            target: camera.offsets,
            delta: [0x200, 0x1000, 0],
            distance: [
                0x800,
                i32::from(values.distance as i16),
                i32::from((values.distance - 0x800) as i16),
            ],
            focal: [
                0x800,
                i32::from(values.focal_length as i16),
                i32::from((values.focal_length - 0x800) as i16),
            ],
            progress: 0,
            step: START_STEP,
            active: true,
        };
    }

    /// Starts a transition to a preset; preset `4` is the rear view.
    ///
    /// Switching between front and rear presets folds the pitch follow angle
    /// into the start offset so the view does not jump.
    pub(crate) fn select_preset(&mut self, preset: usize) {
        let Some(values) = data::CAMERA_PRESETS.get(preset) else {
            return;
        };
        let camera = &mut self.camera;
        let mut pitch = i32::from(camera.offsets[0]);
        let follow = i32::from(self.player.follow[0]);
        if !camera.preset_values.rear && values.rear != 0 {
            pitch += follow;
        } else if camera.preset_values.rear && values.rear == 0 {
            pitch -= follow;
        }
        let current = [
            pitch,
            i32::from(camera.offsets[1]),
            i32::from(camera.offsets[2]),
        ];
        let target = values.angles;
        let distance = camera.distance as i16;
        let focal = camera.focal_length as i16;
        camera.transition = Transition {
            start: current.map(|angle| angle as i16),
            target: target.map(|angle| angle as i16),
            delta: [0, 1, 2].map(|axis| turn_between(current[axis], target[axis]) as i16),
            distance: [
                i32::from(distance),
                i32::from(values.distance as i16),
                i32::from((values.distance as i16).wrapping_sub(distance)),
            ],
            focal: [
                i32::from(focal),
                i32::from(values.focal_length as i16),
                i32::from((values.focal_length as i16).wrapping_sub(focal)),
            ],
            progress: 0,
            step: PRESET_STEP,
            active: true,
        };
        camera.preset_values = PresetValues::of(values);
    }

    /// Starts the end swing: the camera pitches up, turns a full circle and
    /// moves out while the far plane shrinks.
    pub(crate) fn end_camera(&mut self) {
        let camera = &mut self.camera;
        let (pitch, distance, focal) = END_VIEW;
        camera.transition = Transition {
            start: camera.offsets,
            target: [pitch, camera.offsets[1], camera.offsets[2]],
            delta: [pitch.wrapping_sub(camera.offsets[0]), 0x1000, 0],
            distance: [camera.distance, distance, distance - camera.distance],
            focal: [camera.focal_length, focal, focal - camera.focal_length],
            progress: 0,
            step: END_STEP,
            active: true,
        };
    }

    /// Advances the camera transition; after the mission ends the far plane
    /// shrinks by 1/50 per tick while it runs.
    pub(crate) fn step_transition(&mut self) {
        if self.outcome.ended() {
            self.far -= self.far / 50.0;
        }
        let camera = &mut self.camera;
        let transition = &mut camera.transition;
        if transition.progress < 0x1000 {
            let progress = transition.progress;
            for axis in 0..3 {
                let change = Q12(progress).mul(i32::from(transition.delta[axis]));
                camera.offsets[axis] = transition.start[axis].wrapping_add(change as i16);
            }
            camera.distance = transition.distance[0] + Q12(progress).mul(transition.distance[2]);
            camera.focal_length = transition.focal[0] + Q12(progress).mul(transition.focal[2]);
            transition.progress += transition.step;
        } else {
            camera.offsets = transition.target;
            camera.distance = transition.distance[1];
            camera.focal_length = transition.focal[1];
            transition.progress = 0;
            transition.active = false;
        }
    }

    /// Builds the view matrix and translation from the player and camera
    /// angles.
    pub(crate) fn update_view(&mut self) {
        let player = &self.player;
        let camera = &mut self.camera;
        let mut pitch = -i32::from(player.tilt_angles[0]) - i32::from(camera.offsets[0]);
        if !camera.preset_values.rear {
            pitch -= i32::from(player.follow[0]);
        }
        let yaw = -i32::from(camera.offsets[1])
            - i32::from(player.follow[1])
            - i32::from(player.tilt_angles[1]);
        let roll = -i32::from(camera.offsets[2])
            - i32::from(player.follow[2])
            - i32::from(player.tilt_angles[2]);
        let wrap = |angle: i32| (i32::from(angle as i16) + 0x1000) & 0xfff;
        let rx = math::rotation_x(wrap(pitch));
        let ry = math::rotation_y(wrap(yaw));
        let rz = math::rotation_z(wrap(roll));
        camera.matrix = math::multiply(&rz, &math::multiply(&rx, &ry));
        let position = player.position.map(|value| Q12(value).floor());
        let rotated = math::rotate(&camera.matrix, position);
        camera.translation = [-rotated[0], -rotated[1], camera.distance - rotated[2]];
    }

    /// Returns the view-space position of a world position in world units.
    pub(crate) fn to_view(&self, position: [f32; 3]) -> [f32; 3] {
        let m = &self.camera.matrix;
        let t = &self.camera.translation;
        let row = |row: usize| {
            Q12(i32::from(m[row * 3])).to_f32() * position[0]
                + Q12(i32::from(m[row * 3 + 1])).to_f32() * position[1]
                + Q12(i32::from(m[row * 3 + 2])).to_f32() * position[2]
                + t[row] as f32
        };
        [row(0), row(1), row(2)]
    }

    /// Selects the rear view or the current preset again.
    pub(crate) fn toggle_rear_view(&mut self) {
        self.camera.rear_view = !self.camera.rear_view;
        let preset = if self.camera.rear_view {
            REAR_PRESET
        } else {
            self.camera.preset
        };
        self.select_preset(preset);
    }
}
