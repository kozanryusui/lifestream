//! Runs the rider animation scripts and blends the skeleton poses.
//!
//! Every rider state has a script of 64 four-byte commands. The script runs
//! while no pose blend is pending; a command can start a blend, loop, jump,
//! wait for a button, change the rider state or give a jump impulse. Four
//! triggers can redirect the script: a trigger is armed by the script and
//! fired by the simulation (trigger 0 fires on landing).
//!
//! # Commands
//!
//! | Op | Behavior |
//! | --- | --- |
//! | 0, 6 | Stop for this tick |
//! | 1 | Blend to pose `b1` over `b2` ticks with easing `b3`; stop |
//! | 2 | Push a loop of `b1` repeats (depth 3) |
//! | 3 | Loop end |
//! | 4 | Jump to command `b1` |
//! | 5 | Arm trigger `b1` with target `b2` |
//! | 7 | Set the rider state to `b1`; stop |
//! | 8 | Jump impulse of `b1 * 512` |
//! | 9 | Wait until the pad mask `b1` is held (`b2` inverts the pad) |
//! | 10 | Branch on the condition to command `b[condition]` |
//! | 11 | Disarm trigger `b1` |
//! | 12 | Set the impulse counter to `b1` |
//! | 13 | No operation |

use super::math::RADIANS_PER_UNIT;
use crate::{
    data,
    tables::{Rider, RiderState, POSE_COUNT},
};

use std::f32::consts::PI;

/// Commands a script runs at most in a tick; valid scripts stop earlier.
const COMMAND_LIMIT: usize = 256;

/// Names an effect of a script command on the rider.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScriptEffect {
    /// Enters the rider state.
    State(RiderState),
    /// Starts a jump: vertical velocity in Q12 world units per tick.
    Impulse(f32),
}

/// Holds the skeleton pose blend of the rider.
#[derive(Debug, Clone)]
pub(crate) struct Skeleton {
    /// Rider tables.
    pub rider: &'static Rider,
    /// Current bone angles in radians: X, Y, Z per bone.
    pub angles: Vec<[f32; 3]>,
    /// Blend start angles.
    from: Vec<[f32; 3]>,
    /// Blend end angles.
    to: Vec<[f32; 3]>,
    /// Current root offset in world units.
    pub root: [f32; 3],
    /// Blend start root offset.
    root_from: [f32; 3],
    /// Blend end root offset.
    root_to: [f32; 3],
    /// Blend ticks left.
    pub timer: f32,
    /// Blend length in ticks.
    duration: f32,
    /// Easing function index.
    easing: u8,
}

impl Skeleton {
    /// Creates the skeleton with zero angles.
    pub(crate) fn new(rider: &'static Rider) -> Self {
        let bones = rider.bones.len();
        Self {
            rider,
            angles: vec![[0.0; 3]; bones],
            from: vec![[0.0; 3]; bones],
            to: vec![[0.0; 3]; bones],
            root: [0.0; 3],
            root_from: [0.0; 3],
            root_to: [0.0; 3],
            timer: 0.0,
            duration: 0.0,
            easing: 0,
        }
    }

    /// Returns the angles of pose `pose` in radians.
    fn pose(&self, pose: usize) -> Vec<[f32; 3]> {
        let bones = self.rider.bones.len();
        (0..bones)
            .map(|bone| {
                self.rider
                    .poses
                    .get(pose * bones + bone)
                    .map_or([0.0; 3], |angles| {
                        angles.map(|angle| f32::from(angle) * RADIANS_PER_UNIT)
                    })
            })
            .collect()
    }

    /// Returns the root offset of pose `pose`.
    fn root_of(&self, pose: usize) -> [f32; 3] {
        self.rider.roots.get(pose).copied().unwrap_or([0.0; 3])
    }

    /// Starts a blend from the current angles to `pose` over `ticks` ticks.
    ///
    /// A zero-tick blend leaves the angles unchanged.
    pub(crate) fn blend(&mut self, pose: usize, ticks: u8, easing: u8) {
        if pose >= POSE_COUNT {
            return;
        }
        self.from = self.angles.clone();
        self.to = self.pose(pose);
        self.root_from = self.root;
        self.root_to = self.root_of(pose);
        self.duration = f32::from(ticks);
        self.timer = f32::from(ticks);
        self.easing = easing;
    }

    /// Sets the blend start to `pose` and the root start to the current
    /// root; the current angles stay.
    pub(crate) fn set_from(&mut self, pose: usize) {
        if pose >= POSE_COUNT {
            return;
        }
        self.from = self.pose(pose);
        self.root_from = self.root;
    }

    /// Sets the angles between the blend start (`None`) or a pose and the
    /// pose `to` at fraction `t`.
    pub(crate) fn mix(&mut self, from: Option<usize>, to: usize, t: f32) {
        let start = match from {
            Some(pose) => self.pose(pose),
            None => self.from.clone(),
        };
        let end = self.pose(to);
        for (angle, (a, b)) in self.angles.iter_mut().zip(start.iter().zip(end.iter())) {
            for axis in 0..3 {
                angle[axis] = (b[axis] - a[axis]) * t + a[axis];
            }
        }
        let root_start = match from {
            Some(pose) => self.root_of(pose),
            None => self.root_from,
        };
        let root_end = self.root_of(to);
        for axis in 0..3 {
            self.root[axis] = (root_end[axis] - root_start[axis]) * t + root_start[axis];
        }
    }

    /// Advances the blend by a tick.
    pub(crate) fn step(&mut self) {
        if self.timer == 0.0 {
            return;
        }
        self.timer = (self.timer - 1.0).max(0.0);
        let t = (self.duration - self.timer) / self.duration;
        let t = ease(self.easing, t).clamp(0.0, 1.0);
        for (angle, (a, b)) in self
            .angles
            .iter_mut()
            .zip(self.from.iter().zip(self.to.iter()))
        {
            for axis in 0..3 {
                angle[axis] = (b[axis] - a[axis]) * t + a[axis];
            }
        }
        for axis in 0..3 {
            self.root[axis] =
                (self.root_to[axis] - self.root_from[axis]) * t + self.root_from[axis];
        }
    }
}

/// Returns the eased fraction of `t` for easing `easing`.
///
/// | Easing | Function |
/// | --- | --- |
/// | 0 | `t` |
/// | 1 | `(sin((t - 0.5) pi) + 1) / 2` |
/// | 2 | `1 - sin((t + 1) pi / 2)` |
/// | 3 | `-sin((t + 2) pi / 2)` |
///
/// Other values are undefined in the game and use the linear form.
fn ease(easing: u8, t: f32) -> f32 {
    match easing {
        1 => ((t - 0.5) * PI).sin().mul_add(0.5, 0.5),
        2 => 1.0 - ((t + 1.0) * 0.5 * PI).sin(),
        3 => -((t + 2.0) * std::f32::consts::FRAC_PI_2).sin(),
        _ => t,
    }
}

/// Holds the script state of the current rider state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Script {
    /// Command index.
    pub pc: u16,
    /// Loop depth: `0` for no loop, `1..=3` for nested loops.
    depth: i16,
    /// Repeats left per loop level.
    counts: [u8; 4],
    /// Loop start per loop level.
    returns: [u8; 4],
    /// Branch condition of command 10; `0` falls through.
    pub condition: u8,
    /// Impulse counter that the crouch and crash states count down.
    pub impulse: u8,
    /// Armed triggers.
    armed: [bool; 4],
    /// Fired triggers.
    fired: [bool; 4],
    /// Script target per trigger.
    targets: [u8; 4],
}

impl Script {
    /// Resets the script when a rider state starts.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Fires trigger `index`; an armed trigger redirects the script.
    pub(crate) fn fire(&mut self, index: usize) {
        if let Some(fired) = self.fired.get_mut(index) {
            *fired = true;
        }
    }

    /// Returns whether trigger `index` fired and is armed.
    pub(crate) fn fired_and_armed(&self, index: usize) -> bool {
        self.armed.get(index).copied().unwrap_or(false)
            && self.fired.get(index).copied().unwrap_or(false)
    }

    /// Runs the script of `state` for a tick: redirects a fired trigger,
    /// runs commands while no blend is pending, then advances the blend.
    ///
    /// `held` holds the pad bits that the wait command tests. The returned
    /// effects apply in order after the tick.
    pub(crate) fn run(
        &mut self,
        state: &RiderState,
        held: u16,
        skeleton: &mut Skeleton,
    ) -> Vec<ScriptEffect> {
        let mut effects = Vec::new();
        if let Some(index) = (0..4).find(|index| self.fired_and_armed(*index)) {
            self.pc = u16::from(self.targets[index]);
            self.fired[index] = false;
            self.armed[index] = false;
            skeleton.timer = 0.0;
        }
        if skeleton.timer == 0.0 {
            let script = skeleton.rider.scripts.get(state.index()).copied();
            for _ in 0..COMMAND_LIMIT {
                let Some(command) = script
                    .as_ref()
                    .and_then(|script| script.get(usize::from(self.pc)))
                    .copied()
                else {
                    break;
                };
                if self.command(command, held, skeleton, &mut effects) {
                    break;
                }
            }
        }
        skeleton.step();
        effects
    }

    /// Runs a command and returns true when the script stops for this tick.
    fn command(
        &mut self,
        command: [u8; 4],
        held: u16,
        skeleton: &mut Skeleton,
        effects: &mut Vec<ScriptEffect>,
    ) -> bool {
        let [op, b1, b2, b3] = command;
        let level = |depth: i16| usize::try_from(depth).unwrap_or(0).min(3);
        match op {
            1 => {
                skeleton.blend(usize::from(b1), b2, b3);
                self.pc += 1;
                true
            }
            2 => {
                if self.depth >= 3 {
                    return true;
                }
                self.depth += 1;
                let depth = level(self.depth);
                self.returns[depth] = (self.pc as u8).wrapping_add(1);
                self.counts[depth] = b1;
                self.pc += 1;
                false
            }
            3 => {
                if self.depth < 1 {
                    return true;
                }
                let depth = level(self.depth);
                if self.counts[depth] == 0 {
                    self.pc += 1;
                    self.depth -= 1;
                } else {
                    self.counts[depth] -= 1;
                    self.pc = u16::from(self.returns[depth]);
                }
                false
            }
            4 => {
                self.pc = u16::from(b1);
                false
            }
            5 => {
                let index = usize::from(b1).min(3);
                self.armed[index] = true;
                self.fired[index] = false;
                self.targets[index] = b2;
                self.pc += 1;
                false
            }
            7 => {
                // Every script names a state with a handler.
                if let Some(state) = RiderState::from_raw(b1) {
                    effects.push(ScriptEffect::State(state));
                }
                true
            }
            8 => {
                effects.push(ScriptEffect::Impulse(-f32::from(b1) * 512.0));
                self.pc += 1;
                false
            }
            9 => {
                let pad = if b2 != 0 { !held } else { held };
                let mask = data::PAD_MASKS.get(usize::from(b1)).copied().unwrap_or(0);
                if pad & mask == 0 {
                    return true;
                }
                self.pc += 1;
                false
            }
            10 => {
                self.pc = match self.condition {
                    0 => self.pc + 1,
                    condition => {
                        u16::from(command.get(usize::from(condition)).copied().unwrap_or(0))
                    }
                };
                false
            }
            11 => {
                self.armed[usize::from(b1).min(3)] = false;
                self.pc += 1;
                false
            }
            12 => {
                self.impulse = b1;
                self.pc += 1;
                false
            }
            13 => {
                self.pc += 1;
                false
            }
            // Ops 0 and 6 stop; ops above 13 end the script for this tick.
            _ => true,
        }
    }
}
