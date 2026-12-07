//! Simulates the snowboard run without the engine.
//!
//! [`SnowboardSim`] owns the whole run: course tracking, rider, animation,
//! camera, course objects, timer, records, ghost, menus and fades. The
//! scene calls [`SnowboardSim::tick`] 60 times per second with the pad
//! state; the view reads the draw lists the tick leaves behind.
//!
//! # Phases
//!
//! The run moves through [`Phase`]s: a fade to white and an intro camera,
//! the race, then the story exit or the Gold Saucer finish, results, menu
//! and retry. Each phase runs the race physics and draws the course where
//! the game does.
//!
//! # Coordinate space
//!
//! The rider uses Q12 world units (world units times 4096) with Y pointing
//! down. Drawing uses world units relative to the origin of the current
//! course step, the course origin.

pub(crate) mod anim;
pub(crate) mod camera;
pub(crate) mod course;
pub(crate) mod draw;
pub(crate) mod ground;
pub(crate) mod hud;
pub(crate) mod input;
pub(crate) mod layout;
pub(crate) mod math;
pub(crate) mod objects;
mod phase;
pub(crate) mod records;
pub(crate) mod rider;
pub(crate) mod skeleton;
pub(crate) mod sound;

use self::{
    anim::{Script, Skeleton},
    camera::Camera,
    course::{Blocked, Run, Track},
    draw::Frame,
    hud::Hud,
    layout::HudLayout,
    math::{Mat3q, RADIANS_PER_UNIT, UNITS_PER_RADIAN},
    objects::Objects,
    records::{Ghost, Records},
    rider::Body,
    sound::Sound,
};
use crate::{
    data,
    tables::{Rider, RiderState},
};
use lifestream_fixed::{Angle, Q12};
use lifestream_localization::game::SnowboardText;

use rand::rngs::SmallRng;

pub(crate) use phase::Phase;

/// Selects how the time attack ghost shows; the menu lists the options in order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum GhostOption {
    /// Cursor `0`: no ghost.
    #[default]
    Off,
    /// Cursor `1`: a board ghost.
    Board,
    /// Cursor `2`: a sleigh ghost.
    Sleigh,
    /// Cursor `3`: an animated ghost.
    Animated,
}

impl GhostOption {
    /// Returns the option at a menu cursor; cursors past the list are animated.
    pub(crate) fn from_cursor(cursor: i16) -> Self {
        match cursor {
            ..=0 => Self::Off,
            1 => Self::Board,
            2 => Self::Sleigh,
            _ => Self::Animated,
        }
    }

    /// Returns the menu cursor of the option.
    pub(crate) fn cursor(&self) -> i16 {
        match self {
            Self::Off => 0,
            Self::Board => 1,
            Self::Sleigh => 2,
            Self::Animated => 3,
        }
    }
}

/// Holds the snowboard run.
pub(crate) struct SnowboardSim {
    /// HUD text that the run latches when it starts.
    pub text: &'static SnowboardText,
    /// HUD values of the language that the run latches when it starts.
    pub layout: &'static HudLayout,
    /// Course tables of the run.
    pub run: Run,
    /// Rider body.
    pub body: Body,
    /// Rider skeleton blend.
    pub skeleton: Skeleton,
    /// Rider animation script.
    pub script: Script,
    /// Saved branch condition of a crash for the recovery.
    pub recovery_branch: u8,
    /// Place on the course.
    pub track: Track,
    /// Course origin of the current step in world units.
    pub origin: [i32; 3],
    /// Position and place before the tick's motion.
    pub saved: Saved,
    /// Slope heading of the rider's segment point in angle units, `0..0x1000`.
    pub slope: u16,
    /// Heading of the current step in angle units.
    pub segment_heading: i16,
    /// Curve angle of the rider's segment point in angle units.
    pub curve_angle: i16,
    /// Turn of the current step heading, `rotY(segment_heading)`; the
    /// ground normal of the next tick uses it.
    pub heading_matrix: Mat3q,
    /// Camera of the current tick: angles, target and eye offset.
    pub camera: Camera,
    /// Held pad bits.
    pub held_bits: u32,
    /// Pad bits pressed this frame.
    pub pressed_bits: u32,
    /// Frame counter.
    pub frame: u16,
    /// Phase of the run that selects the behaviour of a tick.
    pub phase: Phase,
    /// Phase counter.
    pub counter: i32,
    /// Fade level of the story exit, `0..=0xfd`: the white fade raises it and
    /// the following gray fade lowers it.
    pub story_fade: i32,
    /// Whether the time attack run beat the best time; the goal writes it.
    pub new_record: bool,
    /// Whether the pause menu or the story pause is open.
    pub paused: bool,
    /// Whether the race moves this tick (not paused).
    pub running: bool,
    /// Whether the race clock runs.
    pub clock: bool,
    /// Race time in milliseconds.
    pub time_ms: u32,
    /// Race time fraction in microseconds below a millisecond.
    pub time_micros: u32,
    /// Displayed speed in km/h.
    pub shown_speed: i16,
    /// Stumble and crash count.
    pub stumbles: i16,
    /// Points of popped balloons; the score counts at most 40.
    pub balloon_points: i16,
    /// Gold Saucer course `1..=3`, `0` before a course starts.
    pub course_id: i16,
    /// Gold Saucer time attack: no balloons, the ghost runs.
    pub time_attack: bool,
    /// Gold Saucer acceleration boost.
    pub boost: bool,
    /// Technique, time, balloon and total points.
    pub scores: [i16; 4],
    /// Gold Saucer records.
    pub records: Records,
    /// Gold Saucer ghost.
    pub ghost: Ghost,
    /// Ghost option of the menu.
    pub ghost_kind: GhostOption,
    /// Surface option: `true` draws the checked surface in time attack.
    pub checked_surface: bool,
    /// Whether the board shadow shows.
    pub shadow: bool,
    /// Spray frame counter.
    pub spray_frame: u32,
    /// Board loop sound id, `0` for silence.
    pub board_loop: i16,
    /// Board loop volume.
    pub board_volume: i16,
    /// Whether the story deep snow music volume applies.
    pub deep_snow_music: bool,
    /// Course objects.
    pub objects: Objects,
    /// Gold Saucer HUD, menu and result state.
    pub hud: Hud,
    /// Sound requests of the tick.
    pub sounds: Vec<Sound>,
    /// Draw lists of the tick.
    pub frame_draw: Frame,
    /// Whether the run ended and the scene returns to the field.
    pub finished: bool,
}

/// Holds the rider position and place before a tick's motion.
#[derive(Debug, Clone, Default)]
pub(crate) struct Saved {
    /// Position in Q12 world units.
    pub position: [f32; 3],
    /// Step in the course.
    pub step: i16,
    /// Global step index.
    pub global: i16,
    /// Course triangle under the rider at the save.
    pub triangle: i16,
}

impl SnowboardSim {
    /// Creates the run.
    ///
    /// `rider_index` selects the rider of a Gold Saucer run; the story run
    /// always rides Cloud. `records` holds the Gold Saucer records of the
    /// save.
    pub(crate) fn new(
        text: &'static SnowboardText,
        layout: &'static HudLayout,
        story: bool,
        rider_index: usize,
        records: Records,
    ) -> Self {
        let rider: &'static Rider = match if story { 0 } else { rider_index } {
            1 => &data::TIFA,
            2 => &data::CID,
            _ => &data::CLOUD,
        };
        let run = Run::new(story);
        let locked = run
            .courses
            .iter()
            .map(|course| course.locked != 0)
            .collect();
        let mut sim = Self {
            text,
            layout,
            run,
            body: Body {
                gravity: 4096.0,
                ..Body::default()
            },
            skeleton: Skeleton::new(rider),
            script: Script::default(),
            recovery_branch: 0,
            track: Track {
                locked,
                ..Track::default()
            },
            origin: [0; 3],
            saved: Saved::default(),
            slope: 0,
            segment_heading: 0,
            curve_angle: 0,
            heading_matrix: Mat3q::rotation_y(0),
            camera: Camera::default(),
            held_bits: 0,
            pressed_bits: 0,
            frame: 0,
            phase: Phase::FadeIn,
            counter: 0,
            story_fade: 0,
            new_record: false,
            paused: false,
            running: false,
            clock: false,
            time_ms: 0,
            time_micros: 0,
            shown_speed: 0,
            stumbles: 0,
            balloon_points: 0,
            course_id: 0,
            time_attack: false,
            boost: false,
            scores: [0; 4],
            records,
            ghost: Ghost::default(),
            ghost_kind: GhostOption::Off,
            checked_surface: true,
            shadow: false,
            spray_frame: 0,
            board_loop: 0,
            board_volume: 0x7f,
            deep_snow_music: false,
            objects: Objects::default(),
            hud: Hud::default(),
            sounds: Vec::new(),
            frame_draw: Frame::default(),
            finished: false,
        };
        sim.start();
        sim
    }

    /// Returns the rider position relative to the course origin in world
    /// units.
    pub(crate) fn render_position(&self) -> [f32; 3] {
        [
            self.body.position[0] * 0.000_244_140_63 - self.origin[0] as f32,
            self.body.position[1] * 0.000_244_140_63 - self.origin[1] as f32,
            self.body.position[2] * 0.000_244_140_63 - self.origin[2] as f32,
        ]
    }

    /// Places the rider at a course step with a rider state and clears the
    /// race state.
    ///
    /// The rider starts at the middle of the step's tracking thresholds.
    pub(crate) fn begin_course(&mut self, course: i16, step: i16, state: RiderState) {
        self.time_attack = false;
        self.time_ms = 0;
        self.time_micros = 0;
        self.clock = false;
        self.shown_speed = 0;
        self.paused = false;
        self.stumbles = 0;
        self.balloon_points = 0;
        self.boost = false;
        self.track.ended = false;
        self.deep_snow_music = false;
        self.course_id = 0;
        self.track.course = course;
        self.track.step = step;
        self.camera = Camera::default();
        let segment = self.run.segment(course, step);
        let placement = self.run.step(course, step);
        let heading = placement.map_or(0, |placement| placement.heading);
        let v = |index: usize| segment.map_or([0; 4], |segment| course::vertex(segment, index));
        let local = [
            ((i32::from(v(0)[3]) + i32::from(v(2)[3])) >> 1) as i16,
            ((i32::from(v(3)[1]) + i32::from(v(45)[1])) >> 1) as i16,
            ((i32::from(v(3)[3]) + i32::from(v(5)[3])) >> 1) as i16,
        ];
        let local = Mat3q::rotation_y(heading.wrapping_neg()).apply_short(local);
        self.origin = placement.map_or([0; 3], |placement| placement.origin);
        // The start keeps the air ticks, gravity, normal and carve values of
        // the previous run.
        self.body.position = [
            ((self.origin[0] + i32::from(local[0])) * 0x1000) as f32,
            ((self.origin[1] + i32::from(local[1])) * 0x1000) as f32,
            ((self.origin[2] + i32::from(local[2])) * 0x1000) as f32,
        ];
        self.body.velocity = [0.0; 3];
        self.body.heading = f32::from(heading) * RADIANS_PER_UNIT;
        self.body.tilt = [0.0; 3];
        self.body.tilt_target = [0.0; 3];
        self.body.enter(state);
        self.body.speed = 0;
        // The start search passes the world position as a segment-frame
        // point; the start steps sit at the world origin.
        let world = self.body.position.map(|value| Q12(value as i32).floor());
        self.track.triangle = segment
            .and_then(|segment| course::find_triangle(segment, world[0] as i16, world[2] as i16))
            .unwrap_or(-1);
        self.skeleton.timer = 0.0;
        self.board_loop = 0;
        self.board_volume = 0x7f;
        self.objects.reset(&self.run);
        if !self.run.story {
            self.ghost.reset_recording();
            let locked_b = self.records.best_scores[0] < 0x46;
            let locked_c = self.records.best_scores[1] < 0x46;
            if let Some(flag) = self.track.locked.get_mut(2) {
                *flag = locked_b;
            }
            if let Some(flag) = self.track.locked.get_mut(4) {
                *flag = locked_c;
            }
        }
        self.slope = 0;
        self.segment_heading = 0;
        self.hud.record_saved = false;
        self.counter = 0;
    }

    /// Saves the position and place before a tick's motion.
    pub(crate) fn save_place(&mut self) {
        self.saved = Saved {
            position: self.body.position,
            step: self.track.step,
            global: self.track.global,
            triangle: self.track.triangle,
        };
    }

    /// Restores the position and place of [`Self::save_place`].
    pub(crate) fn restore_place(&mut self) {
        self.body.position = self.saved.position;
        self.track.step = self.saved.step;
        self.track.global = self.saved.global;
        self.track.triangle = self.saved.triangle;
    }

    /// Sets the course origin to the current step's origin.
    pub(crate) fn update_origin(&mut self) {
        if let Some(placement) = self.run.step(self.track.course, self.track.step) {
            self.origin = placement.origin;
        }
    }

    /// Returns the ground normal of the rider's triangle turned by the
    /// heading matrix of the previous tick.
    pub(crate) fn ground_normal(&self) -> Option<[f32; 3]> {
        if self.track.triangle < 0 {
            return None;
        }
        let segment = self.run.segment(self.track.course, self.track.step)?;
        let triangle = course::triangle(segment, self.track.triangle)?;
        let normal = self
            .heading_matrix
            .apply_short(course::triangle_normal(segment, triangle));
        Some(normal.map(f32::from))
    }

    /// Moves the rider along the ground and follows the course.
    ///
    /// A blocked move restores the previous position and bounces the
    /// rider.
    pub(crate) fn track_rider(&mut self) {
        let current = self.body.position.map(|value| value as i32);
        let previous = self.saved.position.map(|value| value as i32);
        // The tracking works on truncated positions and writes them back.
        self.saved.position = previous.map(|value| value as f32);
        self.body.position = current.map(|value| value as f32);
        let result = self
            .track
            .follow(&self.run, Q12(current[0]).floor(), Q12(current[2]).floor());
        if let Err(blocked) = result {
            self.body.position = self.saved.position;
            self.bounce(&blocked);
        }
    }

    /// Stops or reflects the rider at a wall.
    fn bounce(&mut self, blocked: &Blocked) {
        if self.body.state == RiderState::Crouch || self.body.speed < 0x80 {
            self.body.velocity[0] = 0.0;
            self.body.velocity[2] = 0.0;
            return;
        }
        let velocity =
            Angle::atan2_degrees(self.body.velocity[0] as i32, self.body.velocity[2] as i32).0
                & 0xfff;
        let wall = match blocked {
            Blocked::Wall => {
                let segment = self.run.segment(self.track.course, self.track.step);
                let pad = segment.map_or(0, |segment| {
                    i32::from(
                        course::vertex(segment, 8 + (self.track.triangle.max(0) / 6) as usize)[3],
                    )
                });
                let heading = self
                    .run
                    .step(self.track.course, self.track.step)
                    .map_or(0, |step| i32::from(step.heading));
                pad + 0x800 + heading
            }
            Blocked::End | Blocked::LockedA | Blocked::LockedB => {
                i32::from(self.slope as i16) + 0x400
            }
        };
        let turn = ((0x800 - (velocity - (wall & 0x7ff))) * 2) & 0xfff;
        self.body.turn_velocity(turn as f32 * RADIANS_PER_UNIT);
        let impact = if turn > 0x800 { 0x1000 - turn } else { turn };
        self.bump(impact);
    }

    /// Updates the slope heading, the step heading and the camera target
    /// of the rider's segment point; `follow` also turns the race camera.
    pub(crate) fn segment_frame(&mut self, follow: bool) {
        let Some(segment) = self.run.segment(self.track.course, self.track.step) else {
            return;
        };
        let heading = self
            .run
            .step(self.track.course, self.track.step)
            .map_or(0, |step| step.heading);
        let local = self.track.local;
        self.curve_angle = if segment.curve < 1 {
            if segment.curve < 0 {
                let x = i32::from(course::vertex(segment, 6)[0])
                    - i32::from(local[0])
                    - i32::from(segment.curve);
                Angle::atan2_degrees(i32::from(local[2]), x).0 as i16
            } else {
                0
            }
        } else {
            -(Angle::atan2_degrees(
                i32::from(local[2]),
                i32::from(segment.curve) + i32::from(local[0]),
            )
            .0 as i16)
        };
        self.slope = (heading.wrapping_add(self.curve_angle) as u16) & 0xfff;
        self.segment_heading = heading;
        self.heading_matrix = Mat3q::rotation_y(heading);
        self.camera_target();
        if follow {
            self.follow_camera();
        }
    }

    /// Returns the ground height under the rider in world units relative to
    /// the step origin.
    pub(crate) fn ground_height(&self) -> Option<i32> {
        let segment = self.run.segment(self.track.course, self.track.step)?;
        let triangle = course::triangle(segment, self.track.triangle)?;
        let [a, b, c] =
            course::triangle_vertices(&self.run, self.track.course, self.track.step, triangle);
        Some(course::plane_height(
            self.track.local[0],
            self.track.local[2],
            a,
            b,
            c,
        ))
    }

    /// Sets the body tilt targets from the ground normal, or levels them in
    /// the air.
    pub(crate) fn tilt_targets(&mut self) {
        if self.body.air < 9 {
            let normal = self.body.normal;
            self.body.tilt_target[0] = (-normal[2]).atan2(normal[1]);
            self.body.tilt_target[1] = 0.0;
            self.body.tilt_target[2] = normal[0].atan2(normal[1]);
        } else {
            self.body.tilt_target[2] = 0.0;
            self.body.tilt_target[0] = 0.0;
        }
    }

    /// Runs the race physics of a tick: normal, horizontal motion, tracking,
    /// segment frame, ground height, vertical motion and tilt targets.
    pub(crate) fn physics(&mut self) {
        if let Some(normal) = self.ground_normal() {
            self.body.normal = normal;
        }
        self.horizontal_motion();
        self.track_rider();
        self.track.global = self.run.global(self.track.course, self.track.step);
        self.update_origin();
        self.segment_frame(true);
        if let Some(height) = self.ground_height() {
            let origin_y = self
                .run
                .step(self.track.course, self.track.step)
                .map_or(0, |step| step.origin[1]);
            self.body.ground = (height.wrapping_add(origin_y).wrapping_mul(0x1000)) as f32;
        }
        self.vertical_motion();
        self.tilt_targets();
    }

    /// Moves the body tilt toward its targets: X by an eighth and Z by a
    /// quarter of the difference per tick, at least one angle unit.
    pub(crate) fn follow_tilt(&mut self) {
        let step = |target: f32, current: f32, shift: u32| -> f32 {
            let difference = ((target - current) * UNITS_PER_RADIAN) as i32;
            if difference == 0 {
                return current;
            }
            let mut amount = difference.abs() >> shift;
            if amount == 0 {
                amount = 1;
            }
            if difference < 0 {
                amount = -amount;
            }
            amount as f32 * RADIANS_PER_UNIT + current
        };
        self.body.tilt[2] = step(self.body.tilt_target[2], self.body.tilt[2], 3);
        self.body.tilt[0] = step(self.body.tilt_target[0], self.body.tilt[0], 2);
    }

    /// Runs a tick with the held and newly pressed pad bits.
    ///
    /// Random course and rider events draw from `rng`.
    pub(crate) fn tick(&mut self, held: u32, pressed: u32, rng: &mut SmallRng) {
        if self.finished {
            return;
        }
        self.held_bits = held;
        self.pressed_bits = pressed;
        self.frame_draw = Frame {
            scene: true,
            ..Frame::default()
        };
        self.hud.clear();
        self.run_phase(rng);
        self.update_clock();
        self.frame = self.frame.wrapping_add(1);
    }

    /// Advances the race clock by a tick while it runs and refreshes the
    /// shown speed every second frame.
    fn update_clock(&mut self) {
        if !self.running {
            return;
        }
        if self.clock {
            // The game reads the wall clock; a tick lasts 1/60 second.
            self.time_micros += 16_667;
            self.time_ms += self.time_micros / 1000;
            self.time_micros %= 1000;
            self.time_ms = self.time_ms.min(5_999_999);
        }
        if self.frame & 1 != 0 {
            self.shown_speed = ((i32::from(self.body.speed) * 0x96) / 0x800) as i16;
        }
    }
}
