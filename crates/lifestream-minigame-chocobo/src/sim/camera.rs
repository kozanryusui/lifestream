//! Moves the race camera and the camera rig.
//!
//! The camera follows a runner. A rig runs along the course center at the
//! speed of that runner and carries the default eye behind it. Camera presets
//! that runners reach in a watched race switch to a fixed eye, an orbit
//! around the rig or a circle around the runner. When the race ends the
//! camera circles the winner.
//!
//! The camera also selects the drawn waypoint window: [`RaceCamera::window`].

use super::{
    course::Course,
    math::{advance, div, heading, shr},
    runner::{Runner, RUNNER_COUNT},
};
use crate::tables::CameraPreset;
use lifestream_fixed::{vector, Angle, Trig};

use bevy::math::IVec3;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64Trunc;

/// Lane of the camera rig: the course center.
const RIG_LANE: i32 = 0x7f;

/// Mode of the follow camera behind the rig.
const MODE_FOLLOW: u8 = 0xff;
/// Mode of the fixed eye preset.
const MODE_FIXED: u8 = 1;
/// Mode of the rig orbit preset.
const MODE_ORBIT: u8 = 2;
/// Mode of the circle preset.
const MODE_CIRCLE: u8 = 3;
/// Mode of the finish camera around the winner.
const MODE_FINISH: u8 = 10;

/// Eye height above the smoothed ground of the follow camera.
const FOLLOW_EYE_HEIGHT: i32 = 250;
/// Look height above the runner of the follow camera.
const FOLLOW_LOOK_HEIGHT: i32 = 300;
/// Shift of the eye distance behind the rig: `sin >> 3`.
const FOLLOW_SHIFT: u32 = 3;

/// Holds the camera rig: a runner record on the course center.
#[derive(Debug, Clone, Default)]
pub(crate) struct CameraRig {
    /// Last passed waypoint.
    pub waypoint: i32,
    /// Waypoint that the rig heads to after [`Self::waypoint`].
    pub next_waypoint: i32,
    /// Speed in 1/64 course units per frame.
    pub speed: i32,
    /// Position in course units.
    pub position: IVec3,
    /// Fractional X movement in 1/4096 course units.
    sub_x: i32,
    /// Fractional Z movement in 1/4096 course units.
    sub_z: i32,
    /// Heading in `0x1000` units per turn.
    pub heading: i32,
    /// Heading toward the lane point after the next waypoint.
    heading_target: i32,
    /// Smoothed height.
    ground: i32,
}

/// Holds the camera state of the race.
#[derive(Debug, Clone)]
pub(crate) struct RaceCamera {
    /// Camera mode; see the mode constants.
    pub mode: u8,
    /// Mode parameter of the active preset.
    parameter: u8,
    /// Mode values of the active preset.
    values: [i16; 9],
    /// Runner that the camera follows.
    pub followed: usize,
    /// Runner whose record the rig copied last.
    rig_runner: Option<usize>,
    /// Course rig.
    pub rig: CameraRig,
    /// Eye position that the eye moves toward.
    eye_target: IVec3,
    /// Look point that the look point moves toward.
    look_target: IVec3,
    /// Eye position.
    pub eye: IVec3,
    /// Look point.
    pub look: IVec3,
    /// Smoothed ground height under the followed runner.
    ground: i32,
    /// Drawn waypoint window: first and end waypoint.
    pub window: (i32, i32),
    /// Whether the orbit preset restarts the rig at its start waypoint.
    restart_rig: bool,
    /// Whether the eye and look point jump to their targets.
    snap: bool,
}

impl RaceCamera {
    /// Builds the camera with the follow mode on runner 0.
    pub(crate) fn new() -> Self {
        Self {
            mode: MODE_FOLLOW,
            parameter: 0,
            values: [0; 9],
            followed: 0,
            rig_runner: None,
            rig: CameraRig::default(),
            eye_target: IVec3::ZERO,
            look_target: IVec3::ZERO,
            eye: IVec3::ZERO,
            look: IVec3::ZERO,
            ground: 0,
            window: (0, 0),
            restart_rig: false,
            snap: true,
        }
    }

    /// Copies the first preset of the course and keeps the follow mode, as
    /// the race setup does.
    pub(crate) fn seed_preset(&mut self, preset: &CameraPreset) {
        self.parameter = preset.parameter;
        self.values = preset.values;
        self.mode = MODE_FOLLOW;
    }

    /// Applies a camera preset that a runner reached (`FUN_00771697`).
    pub(crate) fn apply_preset(
        &mut self,
        preset: usize,
        runner: usize,
        player_rides: bool,
        presets: &[CameraPreset],
    ) {
        if player_rides {
            self.mode = MODE_FOLLOW;
            return;
        }
        self.restart_rig = true;
        let Some(entry) = presets.get(preset) else {
            return;
        };
        self.followed = runner;
        self.mode = entry.mode;
        self.parameter = entry.parameter;
        self.values = entry.values;
    }

    /// Selects the rig and switches to the finish camera (`FUN_00771f9f`).
    pub(crate) fn prepare(
        &mut self,
        runners: &[Runner; RUNNER_COUNT],
        course: &Course,
        stopped: i32,
        winner: usize,
        player_rides: bool,
    ) {
        let followed = runners.get(self.followed).unwrap_or(&runners[0]);
        if self.mode == MODE_ORBIT {
            let speed = match self.parameter {
                0 => 0,
                1 => followed.speed / 2,
                2 => followed.speed,
                _ => followed.speed << 1,
            };
            if self.restart_rig {
                let start = i32::from(self.values[4]);
                self.copy_runner(
                    followed,
                    self.followed,
                    course,
                    start,
                    course.wrap(start + 1),
                );
                self.rig.speed = speed;
                self.restart_rig = false;
            }
        } else if self.rig_runner != Some(self.followed) {
            self.copy_runner(
                followed,
                self.followed,
                course,
                followed.waypoint,
                followed.next_waypoint,
            );
        }
        if (stopped != 0 && !player_rides) || (player_rides && runners[0].finished) {
            self.followed = winner;
            self.mode = MODE_FINISH;
            self.snap = true;
        }
    }

    /// Restarts the rig from a copy of a runner at a waypoint
    /// (`FUN_0077554d`, `FUN_007757ce`).
    fn copy_runner(
        &mut self,
        runner: &Runner,
        index: usize,
        course: &Course,
        waypoint: i32,
        next_waypoint: i32,
    ) {
        self.rig_runner = Some(index);
        let (sub_x, sub_z, ground) = runner.motion();
        self.rig.sub_x = sub_x;
        self.rig.sub_z = sub_z;
        self.rig.ground = ground;
        self.rig.speed = runner.speed;
        self.rig.heading = runner.heading;
        self.rig.waypoint = waypoint;
        self.rig.next_waypoint = next_waypoint;
        self.rig.position = course.point(waypoint, RIG_LANE);
        let target = course.point(self.rig.next_waypoint, RIG_LANE);
        let direction = vector::normalize_f32(IVec3::new(
            target.x - self.rig.position.x,
            0,
            target.z - self.rig.position.z,
        ));
        self.rig.heading_target = heading(direction.x, direction.z);
    }

    /// Advances the rig along the course (`FUN_00775a45`).
    ///
    /// Returns the waypoint whose triggers the rig passed, if any.
    pub(crate) fn advance_rig(
        &mut self,
        runners: &[Runner; RUNNER_COUNT],
        course: &Course,
        player_rides: bool,
        started: bool,
    ) -> Option<i32> {
        let rig = &mut self.rig;
        let mut passed = None;
        if course.side(rig.next_waypoint, rig.position) >= 0 {
            let mut found = course.wrap(rig.waypoint);
            for candidate in rig.waypoint..rig.waypoint + 0x3c {
                found = course.wrap(candidate);
                if course.side(found, rig.position) < 0 {
                    break;
                }
            }
            rig.waypoint = rig.next_waypoint;
            rig.next_waypoint = found;
            let after = course.point(rig.next_waypoint + 1, RIG_LANE);
            let direction = vector::normalize_f32(IVec3::new(
                after.x - rig.position.x,
                0,
                after.z - rig.position.z,
            ));
            rig.heading_target = heading(direction.x, direction.z);
            passed = Some(rig.waypoint);
        }
        if 3000 < rig.heading - rig.heading_target {
            rig.heading -= 0x1000;
        }
        if rig.heading - rig.heading_target < -3000 {
            rig.heading += 0x1000;
        }
        rig.heading = shr(rig.heading * 7 + rig.heading_target, 3);
        (rig.position.x, rig.sub_x) = advance(
            rig.position.x,
            rig.sub_x,
            shr(TRIG.sin(Angle(rig.heading)).0 * rig.speed, 6),
        );
        (rig.position.z, rig.sub_z) = advance(
            rig.position.z,
            rig.sub_z,
            shr((-TRIG.cos(Angle(rig.heading))).0 * rig.speed, 6),
        );
        let followed = runners.get(self.followed).unwrap_or(&runners[0]);
        let next_left = course.left(rig.next_waypoint);
        let across = course.right(rig.next_waypoint) - next_left;
        let along = next_left - course.left(rig.waypoint);
        let normal = vector::cross_f32(along, across);
        let height = if normal.y == 0 {
            rig.position.y
        } else {
            let anchor = course.left(followed.waypoint);
            let under_runner = ((anchor.x - rig.position.x) * normal.x
                + (anchor.z - rig.position.z) * normal.z
                + normal.y * anchor.y)
                .wrapping_div(normal.y);
            self.ground = shr(self.ground * 7 + under_runner, 3);
            let origin = course.left(rig.waypoint);
            ((origin.x - rig.position.x) * normal.x
                + (origin.z - rig.position.z) * normal.z
                + normal.y * origin.y)
                .wrapping_div(normal.y)
        };
        rig.position.y = (rig.ground + height) / 2;
        rig.ground = rig.position.y;
        if player_rides && started {
            let gap = followed.waypoint - rig.waypoint;
            rig.speed = followed.speed;
            if !followed.finished {
                if gap < 1 {
                    rig.speed = 0;
                } else if 2 < gap {
                    rig.speed += gap * 0x96;
                }
            }
        }
        passed
    }

    /// Computes the eye and look targets and the drawn window (`FUN_007718b0`),
    /// then moves the eye and the look point (`FUN_007720b9`).
    pub(crate) fn update(&mut self, runners: &[Runner; RUNNER_COUNT], course: &Course, frame: i32) {
        let count = course.len().max(1);
        let runner = runners.get(self.followed).unwrap_or(&runners[0]);
        let rig = &self.rig;
        let values = self.values.map(i32::from);
        match self.mode {
            MODE_FIXED => {
                self.eye_target = IVec3::new(values[1], values[2], values[3]);
                if self.parameter == 0 {
                    self.window = (values[4], values[8]);
                    self.look_target = IVec3::new(values[5], values[6], values[7]);
                } else {
                    let start = (runner.waypoint - 0x3c + count) % count;
                    self.window = (start, (start + 0x78) % count);
                    self.look_target = runner.position;
                }
            }
            MODE_ORBIT => {
                self.window = if runner.waypoint < rig.waypoint {
                    ((runner.waypoint - 100 + count) % count, rig.waypoint + 10)
                } else {
                    (rig.waypoint - 0xf, (runner.waypoint + 100 + count) % count)
                };
                self.eye_target = IVec3::new(
                    rig.position.x - (TRIG.sin(Angle(rig.heading)).0 >> FOLLOW_SHIFT),
                    rig.position.y + values[0],
                    rig.position.z - ((-TRIG.cos(Angle(rig.heading))).0 >> FOLLOW_SHIFT),
                );
                self.look_target = IVec3::new(
                    (runner.position.x + rig.position.x) / 2,
                    (runner.position.y + rig.position.y) / 2 + 200,
                    (runner.position.z + rig.position.z) / 2,
                );
            }
            MODE_CIRCLE => {
                let start = (runner.waypoint - 0x3c + count) % count;
                self.window = (start, (start + 0x78) % count);
                let angle = frame << 4;
                self.eye_target = IVec3::new(
                    runner.position.x - div(TRIG.cos(Angle(angle)).0, values[3]),
                    runner.position.y + div(TRIG.cos(Angle(angle)).0, values[1]) + values[2],
                    runner.position.z - div(TRIG.sin(Angle(angle)).0, values[4]),
                );
                self.look_target = runner.position;
            }
            MODE_FINISH => {
                self.window = (count - 0x14, 0x46);
                let angle = frame << 4;
                self.eye_target = IVec3::new(
                    runner.position.x - TRIG.cos(Angle(angle)).0 / 6,
                    runner.position.y + 800,
                    runner.position.z - TRIG.sin(Angle(angle)).0 / 6,
                );
                self.look_target = IVec3::new(
                    runner.position.x,
                    runner.position.y + 200,
                    runner.position.z,
                );
            }
            _ => {
                let start = (rig.waypoint - 10 + count) % count;
                let length = course
                    .waypoint(rig.waypoint)
                    .map(|waypoint| i32::from(waypoint.camera_window))
                    .unwrap_or(0);
                self.window = (start, (start + length) % count);
                self.eye_target = IVec3::new(
                    (self.eye_target.x + rig.position.x
                        - (TRIG.sin(Angle(rig.heading)).0 >> FOLLOW_SHIFT))
                        / 2,
                    self.ground + FOLLOW_EYE_HEIGHT,
                    (self.eye_target.z + rig.position.z
                        - ((-TRIG.cos(Angle(rig.heading))).0 >> FOLLOW_SHIFT))
                        / 2,
                );
                self.look_target = IVec3::new(
                    shr(runner.position.x * 7 + rig.position.x, 3),
                    shr(
                        self.look_target.y * 3 + runner.position.y + FOLLOW_LOOK_HEIGHT,
                        2,
                    ),
                    shr(runner.position.z * 7 + rig.position.z, 3),
                );
            }
        }
        if self.snap {
            self.eye = self.eye_target;
            self.look = self.look_target;
            self.snap = false;
        }
        self.look = IVec3::new(
            shr(self.look.x * 3 + self.look_target.x, 2),
            shr(self.look.y * 7 + self.look_target.y, 3),
            shr(self.look.z * 3 + self.look_target.z, 2),
        );
        self.eye = IVec3::new(
            shr(self.eye.x * 3 + self.eye_target.x, 2),
            shr(self.eye.y * 7 + self.eye_target.y, 3),
            shr(self.eye.z * 3 + self.eye_target.z, 2),
        );
    }

    /// Returns the view depth of a course point in course units.
    pub(crate) fn depth(&self, point: IVec3) -> i32 {
        let forward = (self.look - self.eye).as_vec3().normalize_or_zero();
        forward.dot((point - self.eye).as_vec3()) as i32
    }
}
