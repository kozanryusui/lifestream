//! Moves the rider: state handlers, horizontal and vertical motion, carving
//! and board sounds.
//!
//! Each tick the race runs the ground physics first ([`SnowboardSim::physics`]
//! in `sim::mod`), then the state handler of the current rider state. A
//! handler runs the state's animation script and reads the pad to pick the
//! next state.
//!
//! # States
//!
//! | States | Behavior |
//! | --- | --- |
//! | [`RiderState::Still`], result poses | Frozen pose |
//! | [`RiderState::Ride`], [`RiderState::Land`] | Ride: slow turns, carve, brake, crouch and jump |
//! | [`RiderState::Crouch`] | Turns and jump impulses |
//! | Jumps | Jump poses |
//! | [`RiderState::Stumble`], [`RiderState::StumbleMirrored`] | Stumble with a random swerve |
//! | [`RiderState::Crash`], [`RiderState::CrashBack`], [`RiderState::WallCrash`] | Crash; the back crash reverses the motion |
//! | [`RiderState::Fall`] | Fall |
//! | [`RiderState::RecoverBack`], [`RiderState::Recover`] | Recover and face the slope |
//! | [`RiderState::Start`] | Start pose |
//! | [`RiderState::CarveLeft`], [`RiderState::CarveRight`] | Carve |
//! | Get-up poses | Frozen; up held continues with a crouch |
//! | [`RiderState::Brake`] | Brake |
//! | [`RiderState::SpinLeft`], [`RiderState::SpinRight`] | Spin |
//! | [`RiderState::FinishPose`] | Finish pose |
//! | [`RiderState::FinishTurn`] | Gold Saucer finish turn |
//!
//! # Units
//!
//! Positions and velocities are Q12 world units (world units times 4096)
//! with Y pointing down; velocities are per tick. The speed is
//! `trunc(|v_xz| / 256)`. The heading is in radians.

use super::{
    anim::ScriptEffect,
    input,
    math::{rotate_y, turn_toward, RADIANS_PER_UNIT, UNITS_PER_RADIAN},
    sound::Sound,
    SnowboardSim,
};
use crate::{
    data,
    tables::{RiderState, WallResponse},
};
use lifestream_fixed::{Angle, Trig, Q12};

use rand::{rngs::SmallRng, RngExt};
use std::f32::consts::PI;

/// Heading change of a slow turn per tick: `pi / 64`.
const SLOW_TURN: f32 = 0.049_087_387;
/// Heading change toward the motion per tick: `pi / 128`.
const HEADING_TURN: f32 = 0.024_543_693;

/// Holds the rider body.
#[derive(Debug, Clone, Default)]
pub(crate) struct Body {
    /// Whether the horizontal motion stops.
    pub frozen: bool,
    /// Spin rate or stumble swerve in angle units.
    pub spin_rate: i16,
    /// Spin angle step in angle units.
    pub spin: i16,
    /// Spin ticks left.
    pub spin_ticks: i16,
    /// Carve charge.
    pub charge: i16,
    /// Rider state.
    pub state: RiderState,
    /// Whether the state handler initialised the state (raw state bit `0x8000`).
    pub started: bool,
    /// Ticks in the state.
    pub state_ticks: i16,
    /// Lean amount of a carve or the brake blend.
    pub lean: i16,
    /// Ticks in the air.
    pub air: i16,
    /// Speed: `trunc(|v_xz| / 256)`.
    pub speed: i16,
    /// Ground height under the rider in Q12 world units.
    pub ground: f32,
    /// Position in Q12 world units.
    pub position: [f32; 3],
    /// Velocity in Q12 world units per tick.
    pub velocity: [f32; 3],
    /// Gravity in Q12 world units per tick squared.
    pub gravity: f32,
    /// Horizontal direction of the motion, a unit vector.
    pub direction: [f32; 3],
    /// Body tilt targets in radians: X, unused, Z.
    pub tilt_target: [f32; 3],
    /// Body tilt in radians: X, lean, Z.
    pub tilt: [f32; 3],
    /// Ground normal in the world frame.
    pub normal: [f32; 3],
    /// Acceleration divisor exponent of the ground slope.
    pub shift: i32,
    /// Heading in radians.
    pub heading: f32,
}

impl Body {
    /// Enters a state; its handler initialises it on the next tick.
    pub(crate) fn enter(&mut self, state: RiderState) {
        self.state = state;
        self.started = false;
    }

    /// Rotates the horizontal velocity by `angle` radians.
    pub(crate) fn turn_velocity(&mut self, angle: f32) {
        self.velocity = rotate_y(angle, self.velocity);
    }
}

impl SnowboardSim {
    /// Runs the state handler and the board sound of a race tick.
    ///
    /// A state that its handler has not started restarts its script first.
    pub(crate) fn rider_tick(&mut self, rng: &mut SmallRng) {
        let first = !self.body.started;
        if first {
            self.reset_script();
            self.body.started = true;
            self.body.state_ticks = 0;
        }
        match self.body.state {
            RiderState::Ride | RiderState::Land => self.ride(),
            RiderState::Crouch => self.crouch(first),
            RiderState::Jump
            | RiderState::JumpRight
            | RiderState::JumpLeft
            | RiderState::LipJump => {
                self.body.tilt[1] = 0.0;
                self.run_script();
                self.follow_heading();
            }
            RiderState::Stumble | RiderState::StumbleMirrored => self.stumble(first, rng),
            RiderState::Crash | RiderState::CrashBack | RiderState::WallCrash => self.crash(first),
            RiderState::Fall => {
                if first {
                    self.body.tilt[1] = 0.0;
                    self.stumbles += 1;
                }
                self.slow_down();
                self.run_script();
                self.follow_heading();
            }
            RiderState::RecoverBack | RiderState::Recover => self.recover(first),
            RiderState::Start => {
                self.run_script();
                if self.script.impulse != 0 && self.held(input::UP) {
                    self.body.enter(RiderState::Crouch);
                }
            }
            RiderState::CarveLeft => self.carve_state(first, true),
            RiderState::CarveRight => self.carve_state(first, false),
            RiderState::GetUpFirst
            | RiderState::GetUpSecond
            | RiderState::GetUpThird
            | RiderState::GetUpSlow => {
                if first {
                    self.body.velocity[0] = 0.0;
                    self.body.velocity[2] = 0.0;
                    self.body.frozen = true;
                }
                self.script.condition = u8::from(self.held(input::UP));
                self.run_script();
            }
            RiderState::Brake => self.brake(first),
            RiderState::SpinLeft => self.spin_state(first, -0x80),
            RiderState::SpinRight => self.spin_state(first, 0x80),
            RiderState::FinishPose => self.run_script(),
            RiderState::FinishTurn => self.finish_turn(first),
            RiderState::Still
            | RiderState::ResultBest
            | RiderState::ResultPoor
            | RiderState::ResultGood
            | RiderState::ResultWorst => {
                self.run_script();
                self.body.frozen = true;
            }
        }
        self.body.state_ticks = self.body.state_ticks.wrapping_add(1);
        self.board_sound();
    }

    /// Resets the script and the blend when a state starts.
    pub(crate) fn reset_script(&mut self) {
        self.script.reset();
        self.skeleton.timer = 0.0;
        self.body.frozen = false;
    }

    /// Runs the animation script of the state for a tick and applies its
    /// effects.
    pub(crate) fn run_script(&mut self) {
        if !self.body.started {
            self.reset_script();
        }
        let effects = self
            .script
            .run(&self.body.state, self.held_bits as u16, &mut self.skeleton);
        for effect in effects {
            match effect {
                ScriptEffect::State(state) => self.body.enter(state),
                ScriptEffect::Impulse(velocity) => {
                    self.body.velocity[1] = velocity;
                    self.body.gravity = 4096.0;
                    self.body.air = 1;
                }
            }
        }
    }

    /// Returns true if any of `bits` is held.
    fn held(&self, bits: u32) -> bool {
        self.held_bits & bits != 0
    }

    /// Returns true if any of `bits` was pressed this frame.
    fn pressed(&self, bits: u32) -> bool {
        self.pressed_bits & bits != 0
    }

    /// Returns the ride input state: a jump, carve, brake or crouch.
    ///
    /// `lean` holds the carve lean; a nonzero lean keeps the carve unless
    /// the brake, the crouch or a jump replaces it.
    fn ride_input(&self) -> Option<RiderState> {
        if self.pressed(input::CROSS) && self.body.air <= 7 {
            return Some(self.jump_state());
        }
        if self.held(input::DOWN | input::SQUARE) && self.body.speed > 0x100 {
            return Some(RiderState::Brake);
        }
        if self.body.speed < 0x100 && self.held(input::UP) {
            return Some(RiderState::Crouch);
        }
        None
    }

    /// Ride handler of [`RiderState::Ride`] and [`RiderState::Land`].
    fn ride(&mut self) {
        self.body.tilt[1] = 0.0;
        self.body.shift = 0;
        self.script.condition = u8::from(self.body.speed < 0x100);
        self.run_script();
        if self.pressed(input::CROSS) && self.body.air <= 7 {
            self.body.enter(self.jump_state());
        } else if self.held(input::LEFT) {
            if self.body.speed < 0x21 {
                self.body.heading -= SLOW_TURN;
            } else {
                self.body.enter(RiderState::CarveLeft);
            }
        } else if self.held(input::RIGHT) {
            if self.body.speed < 0x21 {
                self.body.heading += SLOW_TURN;
            } else {
                self.body.enter(RiderState::CarveRight);
            }
        } else if let Some(state) = self.ride_input() {
            self.body.enter(state);
        }
        self.follow_heading();
    }

    /// Returns the jump state: a lip jump above speed `0x400` on a jump
    /// triangle or step, else the jump by the held direction.
    fn jump_state(&self) -> RiderState {
        if self.body.speed > 0x400 {
            if self.track.attribute & 8 != 0 {
                return RiderState::LipJump;
            }
            let lip = self
                .run
                .step(self.track.course, self.track.step)
                .is_some_and(|step| step.flags & crate::tables::LIP != 0);
            if lip {
                return RiderState::LipJump;
            }
        }
        if self.held(input::LEFT) {
            RiderState::JumpLeft
        } else if self.held(input::RIGHT) {
            RiderState::JumpRight
        } else {
            RiderState::Jump
        }
    }

    /// Crouch handler: forward impulses and turns.
    fn crouch(&mut self, first: bool) {
        if first {
            self.body.shift = 1;
        }
        if self.script.impulse != 0 {
            let push = rotate_y(self.body.heading, [0.0, 0.0, -12288.0]);
            self.body.velocity[0] += push[0];
            self.body.velocity[2] += push[2];
            self.script.impulse -= 1;
        }
        let rate = (0x20 - (i32::from(self.body.speed) >> 4)) as f32 * RADIANS_PER_UNIT;
        let turn = if self.held(input::LEFT) {
            -rate
        } else if self.held(input::RIGHT) {
            rate
        } else {
            0.0
        };
        if turn != 0.0 {
            self.body.heading += turn;
            self.body.turn_velocity(turn);
        }
        self.script.condition = u8::from(!(self.body.speed < 0x100 && self.held(input::UP)));
        self.run_script();
        if self.body.state != RiderState::Crouch {
            self.body.shift = 0;
        }
    }

    /// Stumble handler of both stumble states.
    fn stumble(&mut self, first: bool, rng: &mut SmallRng) {
        if first {
            let keep = if self.run.story { 0.5 } else { 0.333_333_34 };
            self.body.spin_rate = if self.body.state != RiderState::Stumble {
                0x18
            } else {
                -0x18
            };
            self.body.tilt[1] = 0.0;
            self.body.velocity[0] *= keep;
            self.body.velocity[2] *= keep;
            self.body.shift = 0;
            self.stumbles += 1;
        }
        let swerve: i16 = if self.held(input::LEFT) {
            -((rng.random_range(0..0x8000u32) & 0xf) as i16 + 4)
        } else if self.held(input::RIGHT) {
            (rng.random_range(0..0x8000u32) & 0xf) as i16 + 4
        } else {
            0
        };
        self.body
            .turn_velocity(f32::from(swerve.wrapping_add(self.body.spin_rate)) * RADIANS_PER_UNIT);
        if self.body.spin_rate != 0 {
            self.body.spin_rate += if self.body.spin_rate < 1 { 2 } else { -2 };
        }
        self.run_script();
        self.follow_heading();
    }

    /// Crash handler of [`RiderState::Crash`], [`RiderState::CrashBack`] and [`RiderState::WallCrash`].
    fn crash(&mut self, first: bool) {
        if first {
            if self.body.state == RiderState::CrashBack {
                self.body.velocity[0] = -self.body.velocity[0];
                self.body.velocity[2] = -self.body.velocity[2];
            }
            self.body.velocity[0] *= 0.5;
            self.body.velocity[2] *= 0.5;
            self.body.tilt[1] = 0.0;
            self.body.shift = 0;
            self.stumbles += 2;
            self.recovery_branch = if self.body.speed < 0x501 {
                0
            } else {
                (self.frame % 3) as u8 + 1
            };
        }
        if self.script.impulse != 0 {
            self.slow_down();
        }
        self.run_script();
        self.follow_heading();
    }

    /// Slows a grounded rider after a crash or a fall.
    fn slow_down(&mut self) {
        if self.body.air < 5 {
            self.body.velocity[0] -= self.body.velocity[0] * 0.03125;
            self.body.velocity[2] -= self.body.velocity[2] * 0.03125;
            if self.body.speed < 0x180 {
                self.body.shift = 3;
            }
            if (self.script.condition == 0 && self.body.speed < 0x100)
                || self.body.state_ticks > 0xf0
            {
                self.body.shift = 0;
                self.script.condition = 1;
            }
        }
    }

    /// Recover handler of both recover states: faces the slope.
    fn recover(&mut self, first: bool) {
        if first {
            self.script.condition = self.recovery_branch;
            self.body.velocity[0] = 0.0;
            self.body.velocity[2] = 0.0;
            self.body.frozen = true;
        }
        self.run_script();
        if self.script.impulse != 0 {
            self.body.heading = turn_toward(
                f32::from(self.slope as i16) * RADIANS_PER_UNIT,
                self.body.heading,
                HEADING_TURN,
            );
        }
    }

    /// Brake handler: blends the brake pose while held.
    fn brake(&mut self, first: bool) {
        if first {
            self.body.spin_rate = 0;
            self.body.lean = 0;
            self.body.shift = 4;
        }
        let target = if self.held(input::DOWN | input::SQUARE) && self.body.spin_rate == 0 {
            0x20
        } else {
            0
        };
        let mut lean = self.body.lean;
        if lean < target {
            lean += 2;
        } else if target < lean {
            lean = (lean - 2).max(0);
        }
        self.body.lean = lean;
        let blend = Trig::F64TruncF32Tau.sin(Angle(i32::from(lean) * 0x20 + 0x800));
        let poses = self.skeleton.rider.state_poses;
        self.skeleton
            .mix(Some(poses[1] as usize), poses[4] as usize, -blend.to_f32());
        if self.body.air == 0 {
            self.body.velocity[0] -= self.body.velocity[0] * 0.03125;
            self.body.velocity[2] -= self.body.velocity[2] * 0.03125;
            self.follow_heading();
        }
        if self.body.lean == 0 {
            self.body.enter(RiderState::Ride);
            self.body.shift = 0;
        }
    }

    /// Carve handler of [`RiderState::CarveLeft`] and [`RiderState::CarveRight`].
    fn carve_state(&mut self, first: bool, left: bool) {
        if first {
            self.body.lean = 0;
            self.body.charge = 0;
            self.body.shift = 0;
            let pose = self.skeleton.rider.state_poses[0] as usize;
            self.skeleton.set_from(pose);
        }
        let direction = if left { input::LEFT } else { input::RIGHT };
        let fast = self.held(input::L1 | input::R1);
        let target = if self.held(direction) {
            if fast {
                0x80
            } else {
                0x20
            }
        } else {
            0
        };
        let mut step = i16::from(fast) + 1;
        if target == 0 {
            step *= 2;
        }
        if self.body.lean < target {
            self.body.lean = (self.body.lean + step).min(target);
        } else if target < self.body.lean {
            self.body.lean = (self.body.lean - step).max(0);
        }
        let mut lean = i32::from(self.body.lean);
        if lean < 0x21 {
            self.body.tilt[1] = 0.0;
        } else {
            let offset = if left {
                (lean - 0x20) * -8
            } else {
                lean * 8 - 0x100
            };
            self.body.tilt[1] = offset as f32 * RADIANS_PER_UNIT;
            lean = 0x20;
        }
        let poses = self.skeleton.rider.state_poses;
        let pose = if left { poses[2] } else { poses[3] };
        self.skeleton
            .mix(None, pose as usize, Q12(lean << 7).to_f32());
        if self.body.lean < 0x21 {
            if self.body.charge != 0 {
                self.body.charge -= 1;
            }
        } else {
            self.body.charge += self.body.lean >> 5;
        }
        let amount = if left {
            -self.body.lean
        } else {
            self.body.lean
        };
        self.carve(i32::from(amount));
        self.follow_heading();
        if self.falls() {
            self.body.enter(if left {
                RiderState::SpinLeft
            } else {
                RiderState::SpinRight
            });
            return;
        }
        if self.pressed(input::CROSS) && self.body.air <= 7 {
            self.body.enter(self.jump_state());
        } else if self.body.lean == 0 {
            let other = if left { input::RIGHT } else { input::LEFT };
            self.body.enter(if self.held(other) {
                if left {
                    RiderState::CarveRight
                } else {
                    RiderState::CarveLeft
                }
            } else {
                RiderState::Ride
            });
        } else if let Some(state) = self.ride_input() {
            self.body.enter(state);
        }
    }

    /// Returns true when a grounded carve leans past the speed limit.
    fn falls(&self) -> bool {
        self.body.air == 0
            && 0x8c - ((i32::from(self.body.speed) * i32::from(self.body.speed)) >> 16)
                < i32::from(self.body.lean)
    }

    /// Bends the velocity by a carve lean.
    ///
    /// Below 25 air ticks: `k = speed^2 >> 15`; the lean scales by
    /// `(0x180 - k) / 0x180` and, after 8 air ticks, by `(24 - air) / 16`.
    /// The velocity turns by `lean / 4` angle units and scales by
    /// `((0x4000 - (k * |lean| >> 4)) >> 2) / 4096`.
    fn carve(&mut self, lean: i32) {
        if self.body.air >= 0x19 {
            return;
        }
        let k = (i32::from(self.body.speed) * i32::from(self.body.speed)) >> 15;
        let mut lean = (0x180 - k).wrapping_mul(lean) / 0x180;
        if self.body.air > 8 {
            lean = lean.wrapping_mul(0x18 - i32::from(self.body.air)) >> 4;
        }
        let turned = rotate_y((lean >> 2) as f32 * RADIANS_PER_UNIT, self.body.velocity);
        let factor = (0x4000 - (k.wrapping_mul(lean.abs()) >> 4)) >> 2;
        self.body.velocity[0] = factor as f32 * turned[0] / 4096.0;
        self.body.velocity[2] = factor as f32 * turned[2] / 4096.0;
    }

    /// Spin handler of [`RiderState::SpinLeft`] and [`RiderState::SpinRight`].
    fn spin_state(&mut self, first: bool, rate: i16) {
        if first {
            self.body.spin_rate = rate;
            self.body.spin = 0;
            self.body.spin_ticks = 0x40;
            self.body.tilt[1] = 0.0;
            self.body.shift = 0;
            self.stumbles += 1;
        }
        self.carve(-i32::from(self.body.lean));
        if self.body.speed < 0x200 {
            self.body.spin_ticks = 0;
        }
        if self.body.spin_ticks == 0 {
            if self.body.spin == 0 {
                self.script.fire(1);
            } else {
                self.body.spin -= self.body.spin_rate >> 1;
            }
        } else {
            if self.body.spin_rate != self.body.spin {
                self.body.spin += self.body.spin_rate >> 3;
            }
            self.body.spin_ticks -= 1;
        }
        self.body.heading += f32::from(self.body.spin) * RADIANS_PER_UNIT;
        self.run_script();
    }

    /// Gold Saucer finish turn handler: turns the rider to face
    /// up the slope and stops.
    fn finish_turn(&mut self, first: bool) {
        if self.run.story {
            return;
        }
        if first {
            self.body.spin = 0;
        }
        if self.script.condition == 0 {
            self.body.velocity[0] -= self.body.velocity[0] * 0.0625;
            self.body.velocity[2] -= self.body.velocity[2] * 0.0625;
            if self.body.spin < 0x40 {
                self.body.spin += 8;
            }
            self.body.heading -= f32::from(self.body.spin) * RADIANS_PER_UNIT;
            let heading = (self.body.heading * UNITS_PER_RADIAN) as i32;
            let difference = (heading - i32::from(self.segment_heading)).abs();
            if (difference + 0x800) & 0xfff < 0x40 {
                self.script.condition = 1;
                self.body.velocity[2] = 0.0;
                self.body.velocity[0] = 0.0;
                self.body.frozen = true;
            }
        }
        self.run_script();
    }

    /// Turns the heading toward the motion above speed `0x7f`.
    pub(crate) fn follow_heading(&mut self) {
        if self.body.speed > 0x7f {
            let motion = self.body.velocity[0].atan2(self.body.velocity[2]);
            self.body.heading = turn_toward(motion + PI, self.body.heading, HEADING_TURN);
        }
    }

    /// Moves the rider horizontally and updates the speed.
    ///
    /// On the ground the slope accelerates the rider along the normal; in
    /// the air the motion slows. A ramp triangle lifts the rider outside the
    /// jump states.
    pub(crate) fn horizontal_motion(&mut self) {
        let body = &mut self.body;
        if !body.frozen {
            if body.air < 1 {
                let scale = 1.0 / (1u32 << (body.shift & 0x1f)) as f32;
                let mut ax = body.normal[0] * scale;
                let factor = 1.0 - f32::from(body.speed) / 2048.0;
                if (ax >= 0.0) == (body.velocity[0] >= 0.0) {
                    ax *= factor;
                }
                let mut az = body.normal[2] * scale;
                if (az >= 0.0) == (body.velocity[2] >= 0.0) {
                    az *= factor;
                }
                if !self.run.story && self.boost {
                    ax *= 2.0;
                    az *= 2.0;
                }
                body.velocity[0] += ax;
                body.velocity[2] += az;
                let jumping = body.state.is_jump();
                if !jumping && self.track.attribute & 8 != 0 {
                    // A ramp lifts the rider by its speed: `speed * 0x800 / 0x800`.
                    let lift = i32::from(body.speed) * 0x800;
                    body.velocity[1] = (lift / 0x800) as f32;
                    body.gravity = 0.0;
                }
            } else {
                let shift = (0x10 - (i32::from(body.air) >> 2)).max(6);
                let factor = 1.0 / (1u32 << (shift & 0x1f)) as f32;
                body.velocity[0] -= body.velocity[0] * factor;
                body.velocity[2] -= body.velocity[2] * factor;
            }
            let length =
                (body.velocity[2] * body.velocity[2] + body.velocity[0] * body.velocity[0]).sqrt();
            // A rider at rest keeps its last direction; the original divides
            // by zero there.
            if length > 0.0 {
                body.direction = [body.velocity[0] / length, 0.0, body.velocity[2] / length];
            }
            body.position[0] += body.velocity[0];
            body.position[2] += body.velocity[2];
        }
        let x = body.velocity[0] * 0.003_906_25;
        let z = body.velocity[2] * 0.003_906_25;
        body.speed = (x * x + z * z).sqrt() as i16;
    }

    /// Moves the rider vertically and lands it on the ground.
    ///
    /// A landing fires trigger 0 and keeps the landing velocity as the
    /// next gravity, reduced by `4096` per landing tick.
    pub(crate) fn vertical_motion(&mut self) {
        let grounded_step = !self.run.story
            && self
                .run
                .step(self.track.course, self.track.step)
                .is_some_and(|step| step.flags & crate::tables::GROUNDED != 0);
        let body = &mut self.body;
        body.velocity[1] += body.gravity;
        body.position[1] += body.velocity[1];
        if grounded_step && body.air == 0 {
            body.position[1] = body.ground;
        }
        if body.position[1] <= body.ground {
            body.air += 1;
            body.gravity = 4096.0;
        } else {
            body.position[1] = body.ground;
            body.gravity = body.velocity[1];
            body.velocity[1] = 0.0;
            body.air = 0;
            self.script.fire(0);
            body.gravity = if body.gravity <= 4096.0 {
                4096.0
            } else {
                body.gravity - 4096.0
            };
        }
    }

    /// Stumbles or slows the rider after a wall hit with impact angle
    /// `impact` (`0..=0x800` angle units).
    pub(crate) fn bump(&mut self, impact: i32) {
        let mut index = self.body.state.index() * 9;
        if self.body.speed > 0x200 {
            index += 1;
        }
        if self.body.speed > 0x500 {
            index += 1;
        }
        if impact > 0x200 {
            index += 3;
        }
        if impact > 0x400 {
            index += 3;
        }
        let Some(response) = data::STUMBLE_STATES
            .get(index / 9)
            .and_then(|row| row.get(index % 9))
        else {
            return;
        };
        let state = match response {
            WallResponse::Ignore => return,
            WallResponse::Slow => {
                self.sounds.extend(Sound::effect(3, 0x135, 0));
                self.body.velocity[0] -= self.body.velocity[0] / 4.0;
                self.body.velocity[2] -= self.body.velocity[2] / 4.0;
                return;
            }
            WallResponse::State(RiderState::Stumble)
                if i32::from(self.track.triangle) % 0xc > 6 =>
            {
                RiderState::StumbleMirrored
            }
            WallResponse::State(state) => *state,
        };
        self.sounds.extend(Sound::effect(3, 0xef, 0));
        self.body.enter(state);
    }

    /// Updates the board loop sound of the state and its speed volume.
    fn board_sound(&mut self) {
        let mut sound = if self.body.air < 9 {
            data::BOARD_SOUNDS
                .get(self.body.state.index())
                .copied()
                .unwrap_or(0)
        } else {
            0
        };
        if sound == 0xed && self.track.attribute & 4 != 0 {
            sound = 0x105;
        }
        if sound != self.board_loop {
            self.board_loop = sound;
            if sound == 0 {
                self.board_volume = 0;
                self.sounds.push(Sound::stop_board());
            } else {
                self.sounds.push(Sound::board(sound));
            }
        }
        if sound != 0 {
            let volume = (self.body.speed >> 3).min(0x7f);
            if volume != self.board_volume {
                self.board_volume = volume;
                self.sounds.push(Sound::board_volume(volume));
            }
        }
    }
}
