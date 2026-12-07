//! Generates the ring of road slices from the course segment script.
//!
//! The road keeps [`RING`] slices. Each generated slice replaces the oldest
//! slice of the ring and advances the road position by 256 units along the
//! heading. Actors and the camera address the road by distance in 1/256 slice
//! units and by a lateral offset in world units.

use super::math::{self, Angles, Mat3, Placement};
use lifestream_fixed::{Angle, Q12};

use bevy::math::IVec3;
use lifestream_formats::minigame::bike::{BikeCourse, RoadSegment, RoadTurn};
use std::array;

/// Number of slices in the ring.
pub(crate) const RING: usize = 80;

/// Road advance per slice along the heading, in world units.
const SLICE_LENGTH: i32 = 256;

/// Road style that hides every later slice.
const END_STYLE: u8 = 4;

/// Describes a generated road slice.
#[derive(Debug, Clone, Default)]
pub(crate) struct Slice {
    /// Number of slices generated before this one; identifies the slice.
    pub serial: i32,
    /// Center position in world units.
    pub position: IVec3,
    /// Pitch, yaw and roll. The pitch only shapes the road position.
    pub angles: Angles,
    /// Rotation `Ry(yaw) * Rz(roll)` that places lateral offsets.
    pub matrix: Mat3,
    /// Road width in world units.
    pub width: i32,
    /// Floor texture index.
    pub style: u8,
    /// Wall texture index, `ring slot & 7`.
    pub wall: u8,
    /// Whether the slice lies past the road end and is not drawn.
    pub hidden: bool,
}

/// Holds the slice ring and the segment script position.
pub(crate) struct Road {
    /// Slices indexed by ring slot.
    pub slices: [Slice; RING],
    /// Number of generated slices; the next slice uses slot `generated % RING`.
    pub generated: i32,
    /// Segment script state.
    generator: Generator,
}

/// Holds the segment script state of the generator.
#[derive(Default)]
struct Generator {
    /// Index of the next segment to load.
    next_segment: usize,
    /// Slices left in the current segment; `0` loads the next segment.
    remaining: i32,
    /// Position of the last slice.
    position: IVec3,
    /// Yaw in `0..0x1000`.
    yaw: i32,
    /// Yaw change per slice.
    yaw_rate: i32,
    /// Turn direction of the current segment.
    turn: Option<RoadTurn>,
    /// Roll at the segment start.
    roll_start: i32,
    /// Roll at the segment end.
    roll_target: i32,
    /// Roll change per slice in 16.16 fixed point.
    roll_step: i32,
    /// Accumulated roll change in 16.16 fixed point.
    roll_sum: i32,
    /// Pitch at the segment start.
    pitch_start: i32,
    /// Pitch at the segment end.
    pitch_target: i32,
    /// Pitch change per slice in 16.16 fixed point.
    pitch_step: i32,
    /// Accumulated pitch change in 16.16 fixed point.
    pitch_sum: i32,
    /// Road width of the current segment.
    width: i32,
    /// Style pattern of the current segment.
    style_pattern: usize,
    /// Position in the style pattern.
    style_step: usize,
    /// Whether a slice with the end style was generated.
    ended: bool,
}

impl Road {
    /// Returns a ring without generated slices.
    ///
    /// The caller generates the first [`RING`] slices before the run starts.
    pub(crate) fn new() -> Self {
        Self {
            slices: array::from_fn(|slot| Slice {
                wall: (slot & 7) as u8,
                ..Slice::default()
            }),
            generated: 0,
            generator: Generator::default(),
        }
    }

    /// Returns the ring slot of a slice serial.
    pub(crate) fn slot(serial: i32) -> usize {
        serial.rem_euclid(RING as i32) as usize
    }

    /// Returns the slice at a road distance in slices.
    pub(crate) fn slice(&self, serial: i32) -> &Slice {
        &self.slices[Self::slot(serial)]
    }

    /// Generates the next slice and returns its ring slot.
    pub(crate) fn generate(&mut self, course: &BikeCourse) -> usize {
        let generator = &mut self.generator;
        if generator.remaining <= 0 {
            generator.load(course);
        }
        let pattern = course.style_patterns.get(generator.style_pattern);
        let period = pattern.map_or(1, Vec::len).max(1);
        generator.style_step = (generator.style_step + 1) % period;
        let style = pattern
            .and_then(|styles| styles.get(generator.style_step))
            .copied()
            .unwrap_or(0);
        let hidden = generator.ended;
        if style == END_STYLE {
            generator.ended = true;
        }
        match generator.turn {
            Some(RoadTurn::YawIncrease) => generator.yaw += generator.yaw_rate,
            Some(RoadTurn::YawDecrease) => generator.yaw -= generator.yaw_rate,
            _ => {}
        }
        generator.remaining -= 1;
        generator.yaw = Angle(generator.yaw).masked().0;
        generator.roll_sum += generator.roll_step;
        let roll = generator.roll_start + (generator.roll_sum >> 16);
        generator.pitch_sum += generator.pitch_step;
        let pitch = generator.pitch_start + (generator.pitch_sum >> 16);
        let heading = Mat3::rot_y(generator.yaw).mul(&Mat3::rot_x(pitch));
        generator.position += heading.apply(IVec3::new(0, 0, SLICE_LENGTH));
        let slot = Self::slot(self.generated);
        let slice = &mut self.slices[slot];
        slice.serial = self.generated;
        slice.position = generator.position;
        slice.angles = Angles {
            pitch,
            yaw: generator.yaw,
            roll,
        };
        slice.matrix = Mat3::rot_y(generator.yaw).mul(&Mat3::rot_z(roll));
        slice.width = generator.width;
        slice.style = style;
        slice.hidden = hidden;
        self.generated += 1;
        slot
    }

    /// Returns the road point at a distance and a lateral offset.
    ///
    /// `distance` is in 1/256 slice units; the low 8 bits interpolate between
    /// two slices. The angles interpolate across the shorter arc.
    pub(crate) fn placement(&self, distance: i32, lateral: i32) -> Placement {
        let serial = distance >> 8;
        let (a, b, fraction) = (self.slice(serial), self.slice(serial + 1), distance & 0xff);
        let from = a.position + a.matrix.apply(IVec3::new(lateral, 0, 0));
        let to = b.position + b.matrix.apply(IVec3::new(lateral, 0, 0));
        Placement {
            position: from + (((to - from) * fraction) >> 8),
            angles: Angles {
                pitch: math::lerp_angle(a.angles.pitch, b.angles.pitch, fraction),
                yaw: math::lerp_angle(a.angles.yaw, b.angles.yaw, fraction),
                roll: math::lerp_angle(a.angles.roll, b.angles.roll, fraction),
            },
        }
    }

    /// Returns the road point at a distance without roll in the angles.
    pub(crate) fn placement_level(&self, distance: i32, lateral: i32) -> Placement {
        let mut placement = self.placement(distance, lateral);
        placement.angles.roll = 0;
        placement
    }
}

impl Generator {
    /// Loads the next segment; the last segment repeats when the script ends.
    fn load(&mut self, course: &BikeCourse) {
        let index = self
            .next_segment
            .min(course.segments.len().saturating_sub(1));
        self.next_segment += 1;
        let Some(segment) = course.segments.get(index) else {
            self.remaining = i32::MAX;
            return;
        };
        self.roll_start = self.roll_target;
        self.roll_sum = 0;
        self.pitch_start = self.pitch_target;
        self.pitch_sum = 0;
        self.remaining = i32::from(segment.length);
        self.turn = Some(segment.turn);
        self.width = i32::from(segment.width);
        self.roll_target = i32::from(segment.roll);
        self.pitch_target = i32::from(segment.pitch);
        self.style_pattern = segment.style_pattern;
        self.style_step = 0;
        let length = i32::from(segment.length);
        self.roll_step = ((self.roll_target - self.roll_start) << 16) / length;
        self.pitch_step = ((self.pitch_target - self.pitch_start) << 16) / length;
        self.yaw_rate = yaw_rate(segment);
    }
}

/// Returns the yaw change per slice of a segment.
///
/// `rate = 2 * trunc(atan2(2048, sqrt12(c * c * 0x1000 - 0x400)))` in angle
/// units, where `sqrt12(x) = trunc(sqrt(x / 4096) * 4096)` and values up to
/// `0x400` give `sqrt12 = 0`.
fn yaw_rate(segment: &RoadSegment) -> i32 {
    let curve = i64::from(segment.curve);
    let square = curve * curve * 0x1000;
    let radius = if square > 0x400 {
        Q12::from_f64_trunc(((square - 0x400) as f64 / 4096.0).sqrt()).0
    } else {
        0
    };
    Angle::atan2(2048, radius).0 * 2
}
