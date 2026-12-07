//! Keeps the Gold Saucer records, scores and ghosts.
//!
//! The best time and the best score per course live in game memory; the
//! five best times and the ghosts live only while the module runs. A time
//! attack records a ghost frame per running tick; a run faster than the
//! course's ghost replaces it when the player retries.
//!
//! # Ghost frames
//!
//! A frame keeps the upper 24 bits of the Q12 position (`x, y, z`) and three
//! angles in units: body tilt X, heading and body tilt Z.

use super::{
    draw::{ModelDraw, ModelKind},
    math::{Mat3q, UNITS_PER_RADIAN},
    GhostOption, SnowboardSim,
};
use crate::data;
use lifestream_fixed::Q12;

use bevy::math::{Mat3, Vec3};

/// Ghost frames a course keeps at most.
pub(crate) const GHOST_FRAMES: usize = 0x2220;
/// Animated ghost TMD object.
const ANIMATED_GHOST: u16 = 0x118;

/// Holds the Gold Saucer records.
#[derive(Debug, Clone, Default)]
pub(crate) struct Records {
    /// Best time per course in milliseconds, `0` for none.
    pub best_times: [u32; 3],
    /// Best score per course.
    pub best_scores: [u8; 3],
    /// Five best times per course in milliseconds, `0` for none.
    pub top_times: [[u32; 5]; 3],
}

impl Records {
    /// Returns the records of the saved best times and scores; the best
    /// time opens each course's top five.
    pub(crate) fn new(best_times: [u32; 3], best_scores: [u8; 3]) -> Self {
        let mut top_times = [[0u32; 5]; 3];
        for (course, top) in top_times.iter_mut().enumerate() {
            top[0] = best_times[course];
        }
        Self {
            best_times,
            best_scores,
            top_times,
        }
    }

    /// Returns the best time of Gold Saucer course `1..=3`.
    pub(crate) fn best_time(&self, course_id: i16) -> u32 {
        usize::try_from(course_id - 1)
            .ok()
            .and_then(|index| self.best_times.get(index))
            .copied()
            .unwrap_or(0)
    }
}

/// Holds a ghost frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct GhostFrame {
    /// Upper 24 bits of the Q12 position.
    pub position: [i32; 3],
    /// Body tilt X, heading and body tilt Z in angle units.
    pub angles: [u16; 3],
}

/// Holds the ghost of a course.
#[derive(Debug, Clone)]
pub(crate) struct CourseGhost {
    /// Whether the course has a ghost.
    pub active: bool,
    /// Frame of the ghost run, `-1` before the first frame.
    pub index: i16,
    /// Ghost frames.
    pub frames: Vec<GhostFrame>,
    /// Time of the ghost run in milliseconds.
    pub time: u32,
}

impl Default for CourseGhost {
    fn default() -> Self {
        Self {
            active: false,
            index: -1,
            frames: Vec::new(),
            time: 0x9999_9999,
        }
    }
}

/// Holds the ghost recording and the course ghosts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ghost {
    /// Frames of the current run.
    pub recording: Vec<GhostFrame>,
    /// Ghost per course `1..=3`.
    pub courses: [CourseGhost; 3],
}

impl Ghost {
    /// Clears the recording and rewinds the course ghosts.
    pub(crate) fn reset_recording(&mut self) {
        self.recording.clear();
        for course in &mut self.courses {
            course.index = -1;
        }
    }

    /// Returns the recorded frame count.
    pub(crate) fn recorded_frames(&self) -> usize {
        self.recording.len()
    }
}

impl SnowboardSim {
    /// Writes the course score: technique, time, balloons and total.
    ///
    /// Technique gives `30 - stumbles / 3`, time `30 - (seconds - par) / 2`,
    /// both at least zero; balloons give at most 40 points.
    pub(crate) fn score(&mut self) {
        let technique = (0x1e - self.stumbles / 3).max(0);
        let seconds = (self.time_ms / 1000) as i32;
        let par = usize::try_from(self.course_id)
            .ok()
            .and_then(|course| data::PAR_TIMES.get(course))
            .copied()
            .map_or(0, i32::from);
        let time = (0x1e - (seconds - par) / 2).clamp(0, 0x1e) as i16;
        let balloons = self.balloon_points.min(0x28);
        self.scores = [technique, time, balloons, technique + time + balloons];
    }

    /// Keeps the practice result: the best time and the best score of the
    /// course.
    pub(crate) fn store_practice(&mut self) {
        let Some(index) = usize::try_from(self.course_id - 1)
            .ok()
            .filter(|index| *index < 3)
        else {
            return;
        };
        let best = self.records.best_times[index];
        if best == 0 || self.time_ms < best {
            self.records.best_times[index] = self.time_ms;
        }
        let total = self.scores[3];
        if i16::from(self.records.best_scores[index]) < total {
            self.records.best_scores[index] = total as u8;
        }
    }

    /// Inserts the time into the course's five best times and returns its
    /// rank `0..=4`, or `5` when it misses the list. Rank 0 also sets the
    /// best time.
    pub(crate) fn insert_time(&mut self) -> usize {
        let Some(index) = usize::try_from(self.course_id - 1)
            .ok()
            .filter(|index| *index < 3)
        else {
            return 5;
        };
        let time = self.time_ms;
        let top = &mut self.records.top_times[index];
        let rank = top
            .iter()
            .position(|entry| *entry == 0 || time < *entry)
            .unwrap_or(5);
        if rank < 5 {
            for slot in (rank..4).rev() {
                top[slot + 1] = top[slot];
            }
            top[rank] = time;
            if rank == 0 {
                self.records.best_times[index] = time;
            }
        }
        rank
    }

    /// Records a ghost frame of a running time attack.
    pub(crate) fn record_ghost(&mut self) {
        if self.course_id == 0 || !self.running || self.ghost.recording.len() >= GHOST_FRAMES {
            return;
        }
        let units = |angle: f32| (angle * UNITS_PER_RADIAN) as i32 as u16;
        self.ghost.recording.push(GhostFrame {
            position: self.body.position.map(|value| (value as i32) >> 8),
            angles: [
                units(self.body.tilt[0]),
                units(self.body.heading),
                units(self.body.tilt[2]),
            ],
        });
    }

    /// Keeps the recording as the ghost of the course.
    pub(crate) fn save_ghost(&mut self) {
        let Some(index) = usize::try_from(self.course_id - 1)
            .ok()
            .filter(|index| *index < 3)
        else {
            return;
        };
        if self.time_ms >= self.ghost.courses[index].time {
            return;
        }
        let ghost = &mut self.ghost.courses[index];
        ghost.active = true;
        ghost.frames = self.ghost.recording.clone();
        ghost.time = self.time_ms;
    }

    /// Advances the course ghost and adds it to the draw list.
    pub(crate) fn draw_ghost(&mut self) {
        let Some(index) = usize::try_from(self.course_id - 1)
            .ok()
            .filter(|index| *index < 3)
        else {
            return;
        };
        let running = self.running;
        let ghost = &mut self.ghost.courses[index];
        if !ghost.active {
            return;
        }
        if running && i32::from(ghost.index) + 1 < ghost.frames.len() as i32 {
            ghost.index += 1;
        }
        let Some(frame) = usize::try_from(ghost.index)
            .ok()
            .and_then(|frame| ghost.frames.get(frame))
            .cloned()
        else {
            return;
        };
        if self.ghost_kind == GhostOption::Off || !self.frame_draw.scene {
            return;
        }
        let [x, heading, z] = frame.angles.map(|angle| angle as i16);
        let rotation = Mat3q::rotation_x(x)
            .mul(&Mat3q::rotation_z(z))
            .mul(&Mat3q::rotation_y(heading.wrapping_neg()));
        let translation = Vec3::new(
            Q12(0x100).mul(frame.position[0]) as f32 - self.origin[0] as f32,
            Q12(0x100).mul(frame.position[1]) as f32 - self.origin[1] as f32,
            Q12(0x100).mul(frame.position[2]) as f32 - self.origin[2] as f32,
        );
        // The compact matrix draws with row vectors; its column form is the
        // transpose.
        let rotation =
            Mat3::from_cols_array(&rotation.0.map(|value| Q12(i32::from(value)).to_f32()));
        let board_or_sleigh = match self.ghost_kind {
            GhostOption::Board => Some(0),
            GhostOption::Sleigh => Some(1),
            GhostOption::Off | GhostOption::Animated => None,
        };
        let (object, attachment) = if let Some(kind) = board_or_sleigh {
            (
                data::GHOST_MODELS.get(kind * 2).copied().unwrap_or(0) as u16,
                data::GHOST_MODELS.get(kind * 2 + 1).copied().unwrap_or(0) as u16,
            )
        } else {
            let animation = usize::from((self.frame >> 1) & 3);
            (
                ANIMATED_GHOST,
                data::GHOST_MODELS.get(4 + animation).copied().unwrap_or(0) as u16,
            )
        };
        for object in [object, attachment] {
            self.frame_draw.models.push(ModelDraw {
                object,
                kind: ModelKind::Ghost(false),
                param: 0,
                rotation,
                translation,
            });
        }
    }
}
