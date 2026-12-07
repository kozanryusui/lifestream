//! Walks the course steps around the rider: ground segments, scenery and
//! step events.
//!
//! The walk starts some steps behind the rider and follows the course
//! forward; at a junction it continues into both branch courses, each
//! starting at its half of the junction's last row. Each step adds a ground
//! piece to the draw list. The first 80 steps add their scenery and queue
//! their global step. The first 20 queued steps run their step events; the
//! later ones only draw a preview of the objects their events would spawn.
//!
//! # Rows
//!
//! A segment's first row continues the previous segment: the walk places it
//! at the previous piece's last row. The first piece of a walk uses its own
//! first row. After a junction the last row splits into 13 points (the
//! seven row points and the six midpoints); branch A starts at points
//! `0..=6`, branch B at points `6..=12`.

use super::{
    course,
    draw::{GroundPiece, ModelDraw, ModelKind},
    math::RADIANS_PER_UNIT,
    SnowboardSim,
};
use crate::{
    data,
    tables::{CourseStep, JUNCTION},
};

use bevy::math::{Mat3, Vec3};
use rand::rngs::SmallRng;
use std::array;

/// Queued steps that run their step events.
///
/// The step events spawn the course objects and start their behaviours, so
/// this keeps the original `0x14` limit.
const EVENT_STEPS: usize = 20;
/// Steps a walk adds scenery for and queues.
///
/// The original adds scenery and runs step events for the same `0x14`
/// steps. Lifestream draws four times as many steps to match the extended
/// ground draw distance; the steps after [`EVENT_STEPS`] draw an object
/// preview.
const DRAW_STEPS: usize = 80;
/// Story tree TMD object.
const STORY_TREE: u16 = 0xe7;
/// Gold Saucer tree TMD object.
const GOLD_TREE: u16 = 0xaf;

/// Holds the placement of a step relative to the course origin.
#[derive(Debug, Clone)]
struct Placement {
    /// Rotation by the step heading.
    rotation: Mat3,
    /// Step origin relative to the course origin.
    translation: Vec3,
}

impl Placement {
    /// Returns the placement of a step: turned by the heading, moved by the
    /// origin offset.
    fn new(step: &CourseStep, origin: [i32; 3]) -> Self {
        let angle = -(f32::from(step.heading) * RADIANS_PER_UNIT);
        let (s, c) = angle.sin_cos();
        // Row-vector rows of the step matrix; a vertex maps to
        // `x * row0 + y * row1 + z * row2 + translation`.
        let rotation = Mat3::from_cols(
            Vec3::new(c, 0.0, s),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-s, 0.0, c),
        );
        Self {
            rotation,
            translation: Vec3::new(
                (step.origin[0] - origin[0]) as f32,
                (step.origin[1] - origin[1]) as f32,
                (step.origin[2] - origin[2]) as f32,
            ),
        }
    }

    /// Returns a segment vertex relative to the course origin.
    fn place(&self, vertex: [i16; 4]) -> Vec3 {
        self.rotation
            * Vec3::new(
                f32::from(vertex[0]),
                f32::from(vertex[1]),
                f32::from(vertex[2]),
            )
            + self.translation
    }
}

/// Holds a row of points and colors that the next piece starts at.
#[derive(Debug, Clone)]
struct Row {
    positions: [Vec3; 7],
    /// Colors `0x00BBGGRR`.
    colors: [u32; 7],
}

/// Holds the split last row of a junction: 13 points.
#[derive(Debug, Clone)]
struct Junction {
    positions: [Vec3; 13],
    colors: [u32; 13],
}

impl Junction {
    /// Splits the last row of a piece into points and midpoints; midpoint
    /// colors average each channel with truncation.
    fn split(positions: &[Vec3; 49], colors: &[u32; 49]) -> Self {
        let mut points = [Vec3::ZERO; 13];
        let mut tints = [0u32; 13];
        for index in 0..6 {
            let (a, b) = (positions[42 + index], positions[43 + index]);
            points[index * 2] = a;
            points[index * 2 + 1] = (a + b) * 0.5;
            let (ca, cb) = (colors[42 + index], colors[43 + index]);
            tints[index * 2] = ca;
            let channel = |shift: u32| (((ca >> shift) & 0xff) + ((cb >> shift) & 0xff)) >> 1;
            tints[index * 2 + 1] =
                (ca & 0xff00_0000) | channel(16) << 16 | channel(8) << 8 | channel(0);
        }
        points[12] = positions[48];
        tints[12] = colors[48];
        Self {
            positions: points,
            colors: tints,
        }
    }

    /// Returns branch half `half` (`0` or `1`) as a row.
    fn half(&self, half: usize) -> Row {
        let start = half * 6;
        Row {
            positions: array::from_fn(|index| self.positions[start + index]),
            colors: array::from_fn(|index| self.colors[start + index]),
        }
    }
}

impl SnowboardSim {
    /// Walks `count` steps from `back` steps behind the rider: adds ground
    /// pieces and scenery when the tick draws, queues the step events, runs
    /// them, draws the object preview of the later steps, then updates the
    /// course objects.
    ///
    /// The step events only run on drawing ticks.
    pub(crate) fn walk_course(&mut self, back: i16, count: i16, rng: &mut SmallRng) {
        let mut steps = Vec::new();
        if self.frame_draw.scene {
            self.walk_pieces(back, count, &mut steps);
        }
        let preview = steps.split_off(steps.len().min(EVENT_STEPS));
        for global in steps {
            self.step_event(global);
        }
        self.preview_objects(&preview);
        self.update_objects(rng);
    }

    /// Adds the ground pieces and scenery of a walk and fills `events` with
    /// the global steps.
    fn walk_pieces(&mut self, back: i16, mut count: i16, events: &mut Vec<i16>) {
        let mut course = self.track.course;
        let mut step = self.track.step - back;
        if step < 0 {
            let parent = self
                .run
                .course(course)
                .map_or(-1, |definition| definition.parent);
            if parent < 0 {
                step = 0;
            } else {
                course = i16::from(parent);
                step = (self.run.len(course) + step).max(0);
            }
        }
        let checker = self.time_attack && self.checked_surface;
        let mut second_branch: i16 = 0;
        let mut second_count: i16 = 0;
        // The first piece takes its first row colors from the previous step.
        let first_colors = self.first_row_colors(course, step);
        let Some(piece) = self.piece(course, step, None, Some(first_colors), checker) else {
            return;
        };
        let mut junction = self
            .is_junction(course, step)
            .then(|| Junction::split(&piece.0, &piece.1));
        let mut previous = Some(piece.0);
        let mut previous_colors = piece.1;
        self.queue_step(course, step, events);
        loop {
            loop {
                let remaining = count;
                count -= 1;
                if remaining <= 0 {
                    break;
                }
                let row;
                if self.is_junction(course, step) {
                    let definition = self.run.course(course);
                    let branch = definition.map_or(-1, |definition| definition.branches[0]);
                    second_branch =
                        definition.map_or(0, |definition| i16::from(definition.branches[1]));
                    course = i16::from(branch);
                    step = 0;
                    count -= 1;
                    second_count = count;
                    row = junction.as_ref().map(|junction| junction.half(0));
                } else {
                    step += 1;
                    if step >= self.run.len(course) {
                        break;
                    }
                    row = previous.map(|positions| Row {
                        positions: [
                            positions[42],
                            positions[43],
                            positions[44],
                            positions[45],
                            positions[46],
                            positions[47],
                            positions[48],
                        ],
                        colors: [
                            previous_colors[42],
                            previous_colors[43],
                            previous_colors[44],
                            previous_colors[45],
                            previous_colors[46],
                            previous_colors[47],
                            previous_colors[48],
                        ],
                    });
                }
                let Some(piece) = self.piece(course, step, row, None, checker) else {
                    break;
                };
                if self.is_junction(course, step) {
                    junction = Some(Junction::split(&piece.0, &piece.1));
                }
                previous = Some(piece.0);
                previous_colors = piece.1;
                self.queue_step(course, step, events);
            }
            if second_branch == 0 {
                break;
            }
            course = second_branch;
            second_branch = 0;
            step = 0;
            count = second_count;
            let row = junction.as_ref().map(|junction| junction.half(1));
            let Some(piece) = self.piece(course, step, row, None, checker) else {
                break;
            };
            if self.is_junction(course, step) {
                junction = Some(Junction::split(&piece.0, &piece.1));
            }
            previous = Some(piece.0);
            previous_colors = piece.1;
            self.queue_step(course, step, events);
        }
    }

    /// Returns whether step `step` of `course` holds a junction segment.
    fn is_junction(&self, course: i16, step: i16) -> bool {
        self.run
            .segment(course, step)
            .is_some_and(|segment| segment.kind == JUNCTION)
    }

    /// Returns the first row colors of the first piece of a walk: the
    /// previous step's last row, the parent course's last step's last row,
    /// or the segment's own first row.
    fn first_row_colors(&self, course: i16, step: i16) -> [u32; 7] {
        let row = |segment: &crate::tables::Segment, start: usize| {
            let mut colors = [0u32; 7];
            for (index, color) in colors.iter_mut().enumerate() {
                *color = segment.colors.get(start + index).copied().unwrap_or(0);
            }
            colors
        };
        if step >= 1 {
            if let Some(segment) = self.run.segment(course, step - 1) {
                return row(segment, 42);
            }
        } else {
            let parent = self
                .run
                .course(course)
                .map_or(-1, |definition| definition.parent);
            if parent >= 0 {
                let parent = i16::from(parent);
                if let Some(segment) = self.run.segment(parent, self.run.len(parent) - 1) {
                    return row(segment, 42);
                }
            }
        }
        self.run
            .segment(course, step)
            .map_or([0; 7], |segment| row(segment, 0))
    }

    /// Adds the ground piece of a step and returns its positions and colors.
    ///
    /// `row` replaces the first row positions and colors; `first_colors`
    /// replaces only the first row colors.
    fn piece(
        &mut self,
        course: i16,
        step: i16,
        row: Option<Row>,
        first_colors: Option<[u32; 7]>,
        checker: bool,
    ) -> Option<([Vec3; 49], [u32; 49])> {
        let placement = self.run.step(course, step)?;
        let segment_index = usize::from(placement.segment);
        let segment = self.run.segments.get(segment_index)?;
        let transform = Placement::new(placement, self.origin);
        let mut positions = [Vec3::ZERO; 49];
        let mut colors = segment.colors;
        for (index, position) in positions.iter_mut().enumerate() {
            *position = transform.place(course::vertex(segment, index));
        }
        if let Some(colors_first) = first_colors {
            colors[..7].copy_from_slice(&colors_first);
        }
        if let Some(row) = row {
            positions[..7].copy_from_slice(&row.positions);
            colors[..7].copy_from_slice(&row.colors);
        }
        let checker = checker.then(|| {
            data::CHECKER_COLORS
                .get(usize::try_from(course).unwrap_or(0))
                .copied()
                .unwrap_or([0; 2])
        });
        self.frame_draw.ground.push(GroundPiece {
            segment: segment_index,
            positions: positions.map(|position| position.to_array()),
            colors,
            checker,
        });
        if self.frame_draw.queued < DRAW_STEPS {
            self.frame_draw.queued += 1;
            self.add_scenery(placement, segment_index, &transform);
        }
        Some((positions, colors))
    }

    /// Queues a step for the step events or the object preview.
    fn queue_step(&self, course: i16, step: i16, events: &mut Vec<i16>) {
        if events.len() < DRAW_STEPS {
            events.push(self.run.global(course, step));
        }
    }

    /// Adds the scenery of a step: its objects and attachments, or six trees
    /// at fixed segment vertices.
    fn add_scenery(&mut self, placement: &CourseStep, segment: usize, transform: &Placement) {
        let mut scenery = placement.scenery;
        if scenery == 0 {
            let Some(segment) = self.run.segments.get(segment) else {
                return;
            };
            let tree = if self.run.story {
                STORY_TREE
            } else {
                GOLD_TREE
            };
            for vertex in data::TREE_VERTICES {
                let position = transform.place(course::vertex(segment, vertex));
                self.frame_draw.models.push(ModelDraw {
                    object: tree,
                    kind: ModelKind::Textured,
                    param: 0,
                    rotation: transform.rotation,
                    translation: position,
                });
            }
            return;
        }
        loop {
            self.frame_draw.models.push(ModelDraw {
                object: (scenery & 0xff) as u16,
                kind: ModelKind::Flat,
                param: 0,
                rotation: transform.rotation,
                translation: transform.translation,
            });
            scenery >>= 8;
            if scenery == 0 {
                break;
            }
        }
    }
}
