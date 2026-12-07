//! Holds Super Nova's word camera program and evaluates it in native integers.
//!
//! The gate starts the camera on main counter 1, before the main counter's
//! own work. The program places eye and focus in native battle coordinates
//! around the world origin; its transform has zero angles and zero
//! translation. Both lanes advance on 1717 battle frames, and the frame after
//! that ends the program, so the camera keeps the last view through main
//! counter 1717.
//!
//! The camera owns its lane state. [`start`] evaluates the whole program once
//! with the original's integer arithmetic (truncating division, 16-bit
//! coordinates, Q12 shapes without an endpoint snap) and starts a camera that
//! moves each lane to the evaluated coordinate on every battle frame. The
//! integer evaluation keeps the small endpoint errors of the original.
//!
//! # Lane operations
//!
//! Each word applies to the eye or the focus lane. Parsing on a battle frame
//! continues until both lanes have a nonzero clock; then both lanes advance,
//! the eye first, and both clocks decrease.
//!
//! | [`Word`] | Effect on the lane |
//! | --- | --- |
//! | [`Word::Hold`] | Keeps the coordinate for the duration. |
//! | [`Word::Set`] | Replaces the coordinate without a clock. |
//! | [`Word::Linear`] | Adds `trunc((destination - start) / duration)` on each frame. |
//! | [`Word::Distance`] | Moves a reference point linearly and changes the distance from the other lane linearly; the lane sits at that distance from the other lane, toward the reference. |
//! | [`Word::Ease`] | Writes `start + (delta * shape(phase) >> 12)` with phase step `trunc(0x1000 / duration)`. |
//! | [`Word::Suppress`] | Keeps the coordinate and stops its publication for the duration. |

use crate::native::world_float;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::recipe::{
    CameraCommand, CameraMotion, CameraProgramRecipe, EffectAnchor, EffectOperation, FrameHeading,
    FrameRecipe, FrameSlot,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Defines the frame slot that holds the world origin; the stage fracture captures the same frame in slot 0.
const WORLD: usize = 0;

/// Defines the camera lifetime in battle frames: 1717 advancing frames and the frame that reads the terminator.
const CAMERA_TICKS: u16 = 1718;

/// Selects the camera lane of a word; word bit `0x40` selects the eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    /// Lane 0: the point that the camera looks at.
    Focus,
    /// Lane 1: the camera position.
    Eye,
}

/// Holds a word of the camera program with its native operands.
///
/// Coordinates are native battle units; durations are battle frames.
enum Word {
    /// Operation 0: keeps the coordinate for a duration.
    Hold(Lane, i16),
    /// Operation 1: replaces the coordinate.
    Set(Lane, [i16; 3]),
    /// Operation 2: moves linearly toward a destination over a duration.
    Linear(Lane, i16, [i16; 3]),
    /// Operation 3: moves at a changing distance from the other lane over a duration.
    Distance(Lane, i16, [i16; 3]),
    /// Operation 5: moves toward a destination over a duration with a signed shape control.
    Ease(Lane, i16, i16, [i16; 3]),
    /// Operation 9: keeps the coordinate and suppresses its publication for a duration.
    Suppress(Lane, i16),
}

use Lane::{Eye, Focus};
use Word::{Distance, Ease, Hold, Linear, Set, Suppress};

/// Lists the 808-byte camera program in execution order; the terminator `0xffff` follows the last word.
#[rustfmt::skip]
const PROGRAM: &[Word] = &[
    Suppress(Focus, 0), Suppress(Eye, 0),
    Set(Focus, [0, -3000, -5000]), Set(Eye, [0, -3000, 15000]),
    Hold(Focus, 20), Hold(Eye, 20), Hold(Focus, 60), Hold(Eye, 60),
    Linear(Eye, 155, [-600, 4800, -29600]),
    Ease(Focus, 25, -496, [3500, -3000, -5000]),
    Ease(Focus, 26, 496, [7000, -3000, -5000]),
    Ease(Focus, 25, -704, [8500, 1000, -6500]),
    Ease(Focus, 26, 704, [10000, 5000, -8000]),
    Ease(Focus, 26, -448, [5000, 0, -9000]),
    Ease(Focus, 27, 448, [0, -5000, -10000]),
    Linear(Focus, 75, [-125, -2958, -14083]),
    Linear(Eye, 30, [-55, -4101, -11796]),
    Distance(Eye, 15, [425, -3775, -12450]),
    Linear(Eye, 30, [2925, -3775, -12450]),
    Linear(Focus, 30, [0, 0, -20000]),
    Linear(Eye, 30, [-125, -2091, -15716]),
    Hold(Focus, 75),
    Linear(Eye, 75, [-160, -1692, -16492]),
    Linear(Focus, 45, [-300, -100, -19800]),
    Ease(Eye, 45, -704, [-300, -100, -19800]),
    Hold(Focus, 20), Hold(Eye, 20),
    Set(Focus, [-200, 100, 0]), Set(Eye, [0, 100, 2500]),
    Hold(Focus, 30), Hold(Eye, 30),
    Hold(Focus, 55),
    Linear(Eye, 55, [-4000, 500, 12000]),
    Set(Focus, [500, 500, 0]), Set(Eye, [0, -15000, 30000]),
    Linear(Focus, 50, [0, 200, 0]),
    Ease(Eye, 50, 704, [0, 400, 5000]),
    Set(Focus, [1500, 600, 0]), Set(Eye, [1500, 600, 8000]),
    Hold(Focus, 30),
    Ease(Eye, 30, 640, [1500, 600, 7000]),
    Ease(Focus, 65, -640, [3500, 1600, 0]),
    Hold(Eye, 65),
    Set(Focus, [0, 200, 500]), Set(Eye, [-200, -150, 30000]),
    Hold(Focus, 70),
    Ease(Eye, 70, 384, [-200, -150, 5000]),
    Hold(Focus, 30), Hold(Eye, 30),
    Linear(Focus, 15, [0, 300, 0]),
    Ease(Eye, 15, 704, [-5000, -5000, 15000]),
    Hold(Focus, 25), Hold(Eye, 25), Hold(Focus, 20), Hold(Eye, 20),
    Set(Focus, [0, 1000, 0]), Set(Eye, [900, 500, 20000]),
    Hold(Focus, 90),
    Ease(Eye, 90, 384, [-2000, 2000, 10000]),
    Set(Focus, [0, 1000, 0]), Set(Eye, [0, 1000, 20000]),
    Hold(Focus, 30), Hold(Eye, 30),
    Set(Focus, [0, -450, 700]), Set(Eye, [700, -450, 2000]),
    Hold(Focus, 22), Hold(Eye, 22),
    Set(Focus, [0, 100, 0]), Set(Eye, [0, 0, 3000]),
    Hold(Focus, 45), Hold(Eye, 24),
    Linear(Eye, 21, [0, 0, 2000]),
    Set(Focus, [0, 100, 200]), Set(Eye, [-2000, 100, 200]),
    Hold(Focus, 20), Hold(Eye, 20),
    Set(Focus, [0, 25, 1020]), Set(Eye, [-300, 25, 1020]),
    Linear(Focus, 90, [0, 0, 900]),
    Linear(Eye, 90, [-4000, 0, 1400]),
    Set(Focus, [50, -5, 1650]), Set(Eye, [0, 20, 1950]),
    Linear(Focus, 90, [0, 100, 1650]),
    Linear(Eye, 90, [0, 100, 3650]),
    Set(Focus, [0, 240, 4500]), Set(Eye, [4000, 240, 6500]),
    Linear(Focus, 120, [0, 0, 3200]),
    Linear(Eye, 120, [300, 0, 3800]),
    Hold(Focus, 20), Hold(Eye, 20),
    Set(Focus, [0, -3000, -5000]), Set(Eye, [0, -3000, 15000]),
    Hold(Focus, 60), Hold(Eye, 60),
    Set(Focus, [0, -4000, -5000]), Set(Eye, [0, -4000, 2000]),
    Hold(Focus, 80), Hold(Eye, 80),
    Set(Focus, [0, -500, 0]), Set(Eye, [8000, -1000, 1500]),
    Hold(Focus, 40), Hold(Eye, 40),
    Linear(Focus, 60, [0, -500, 1500]),
    Linear(Eye, 60, [5000, 0, 3000]),
    Hold(Focus, 10), Hold(Eye, 10),
    Set(Focus, [0, -2500, 0]), Set(Eye, [0, -2500, 25000]),
    Hold(Focus, 70), Hold(Eye, 70),
];

/// Selects the motion that a lane applies when it advances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Keeps the coordinate: operations 0 and 1.
    Hold,
    /// Adds the velocity.
    Linear,
    /// Moves the reference point and the distance.
    Distance,
    /// Advances the shaped phase.
    Ease,
    /// Keeps the coordinate without publication.
    Suppress,
}

/// Holds a lane's native integer state.
#[derive(Clone)]
struct LaneState {
    /// Active motion.
    mode: Mode,
    /// Frames left before the parser reads further words for this lane.
    clock: i16,
    /// Published native coordinate.
    position: [i16; 3],
    /// Native start of an eased motion or reference point of a distance motion.
    origin: [i16; 3],
    /// Native velocity per frame, or the eased displacement.
    velocity: [i16; 3],
    /// Distance from the other lane in native units, or the Q12 eased phase.
    distance: i32,
    /// Distance change per frame, or the Q12 phase step.
    rate: i32,
    /// Signed shape control of an eased motion.
    shape: i16,
}

impl LaneState {
    /// Returns an idle lane at the native origin.
    fn new() -> Self {
        Self {
            mode: Mode::Hold,
            clock: 0,
            position: [0; 3],
            origin: [0; 3],
            velocity: [0; 3],
            distance: 0,
            rate: 0,
            shape: 0,
        }
    }

    /// Applies a word's setup with the other lane's state.
    fn apply(&mut self, word: &Word, other: &LaneState) -> Result<()> {
        match word {
            Hold(_, duration) | Suppress(_, duration) => {
                ensure!(*duration >= 0, "camera hold duration is negative");
                self.mode = if matches!(word, Hold(..)) {
                    Mode::Hold
                } else {
                    Mode::Suppress
                };
                self.clock = *duration;
            }
            Set(_, position) => {
                self.mode = Mode::Hold;
                self.position = *position;
            }
            Linear(_, duration, target) => {
                ensure!(*duration > 0, "camera motion duration is not positive");
                self.mode = Mode::Linear;
                self.clock = *duration;
                self.velocity = velocity(&self.position, target, *duration);
            }
            Distance(_, duration, target) => {
                ensure!(*duration > 0, "camera motion duration is not positive");
                let distance = isqrt(&difference(&other.position, &self.position));
                self.mode = Mode::Distance;
                self.clock = *duration;
                self.origin = self.position;
                self.velocity = velocity(&self.position, target, *duration);
                // A linear other lane is measured at its final coordinate.
                let endpoint = if other.mode == Mode::Linear {
                    std::array::from_fn(|axis| {
                        other.position[axis]
                            .wrapping_add(other.velocity[axis].wrapping_mul(other.clock))
                    })
                } else {
                    other.position
                };
                let end = isqrt(&difference(target, &endpoint));
                self.distance = distance;
                self.rate = (end - distance) / i32::from(*duration);
            }
            Ease(_, duration, shape, target) => {
                ensure!(*duration > 0, "camera motion duration is not positive");
                self.mode = Mode::Ease;
                self.clock = *duration;
                self.shape = *shape;
                self.distance = 0;
                self.rate = 0x1000 / i32::from(*duration);
                self.origin = self.position;
                self.velocity = difference(target, &self.position);
            }
        }
        Ok(())
    }

    /// Advances the lane by a frame with the other lane's current coordinate and decreases the clock.
    fn advance(&mut self, other: &[i16; 3]) {
        match self.mode {
            Mode::Hold | Mode::Suppress => {}
            Mode::Linear => {
                self.position = std::array::from_fn(|axis| {
                    self.position[axis].wrapping_add(self.velocity[axis])
                });
            }
            Mode::Distance => {
                self.origin =
                    std::array::from_fn(|axis| self.origin[axis].wrapping_add(self.velocity[axis]));
                self.distance = self.distance.wrapping_add(self.rate);
                let toward: [i32; 3] = std::array::from_fn(|axis| {
                    i32::from(other[axis]) - i32::from(self.origin[axis])
                });
                let unit = normalize_q12(&toward);
                self.position = std::array::from_fn(|axis| {
                    other[axis]
                        .wrapping_sub(Q12(i32::from(unit[axis])).mul_wrapping(self.distance) as i16)
                });
            }
            Mode::Ease => {
                self.distance = self.distance.wrapping_add(self.rate);
                let shaped = shape(self.distance, i32::from(self.shape));
                self.position = std::array::from_fn(|axis| {
                    self.origin[axis].wrapping_add(
                        Q12(shaped).mul_wrapping(i32::from(self.velocity[axis])) as i16,
                    )
                });
            }
        }
        self.clock -= 1;
    }
}

/// Returns `trunc((target - start) / duration)` per axis, narrowed to 16 bits.
fn velocity(start: &[i16; 3], target: &[i16; 3], duration: i16) -> [i16; 3] {
    std::array::from_fn(|axis| {
        ((i32::from(target[axis]) - i32::from(start[axis])) / i32::from(duration)) as i16
    })
}

/// Returns `a - b` per axis with 16-bit wrapping.
fn difference(a: &[i16; 3], b: &[i16; 3]) -> [i16; 3] {
    std::array::from_fn(|axis| a[axis].wrapping_sub(b[axis]))
}

/// Returns the truncated length of a native vector.
fn isqrt(vector: &[i16; 3]) -> i32 {
    let squares: f64 = vector.iter().map(|value| f64::from(*value).powi(2)).sum();
    squares.sqrt() as i32
}

/// Normalizes a native vector to truncated Q12 components in single precision; a zero vector gives zero.
fn normalize_q12(vector: &[i32; 3]) -> [i16; 3] {
    let components = vector.map(|value| value as f32);
    let length = components
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    if length <= 0.0 {
        return [0; 3];
    }
    let scale = 4096.0 / length;
    components.map(|value| (value * scale) as i16)
}

/// Shapes a Q12 phase with a signed control.
///
/// The control's high byte counts quarter-sine iterations; its low byte plus
/// one weights the shaped phase against the linear phase in 1/256 steps. A
/// nonpositive control mirrors the iterations about the end of the phase.
fn shape(phase: i32, control: i32) -> i32 {
    let magnitude = control.abs();
    // The quarter sine takes `phase / 4`: 0x1000 phase units span 0x400 angle units.
    let iterate = |mut value: i32| {
        for _ in 0..(magnitude >> 8) {
            value = Trig::DegreesTruncShifted.sin(Angle(value / 4)).0;
        }
        value
    };
    let shaped = if control < 1 {
        0x1000 - iterate(0x1000 - phase)
    } else {
        iterate(phase)
    };
    let weight = (magnitude & 0xff) + 1;
    (shaped * weight + phase * (0x100 - weight)) >> 8
}

/// Holds the native eye and focus of an advancing frame.
struct Frame {
    eye: [i16; 3],
    focus: [i16; 3],
    /// A [`Word::Set`] word applied before this frame advanced, so the view jumps.
    cut: bool,
}

/// Evaluates the program and returns each advancing frame.
fn evaluate() -> Result<Vec<Frame>> {
    let mut eye = LaneState::new();
    let mut focus = LaneState::new();
    let mut words = PROGRAM.iter();
    let mut frames = Vec::new();
    loop {
        let mut cut = false;
        while eye.clock == 0 || focus.clock == 0 {
            let Some(word) = words.next() else {
                return Ok(frames);
            };
            let lane = match word {
                Hold(lane, _)
                | Set(lane, _)
                | Linear(lane, ..)
                | Distance(lane, ..)
                | Ease(lane, ..)
                | Suppress(lane, _) => lane,
            };
            cut |= matches!(word, Set(..));
            match lane {
                Eye => eye.apply(word, &focus)?,
                Focus => focus.apply(word, &eye)?,
            }
        }
        // The eye advances first; the focus then measures from the moved eye.
        eye.advance(&focus.position);
        focus.advance(&eye.position);
        if eye.mode == Mode::Suppress || focus.mode == Mode::Suppress {
            bail!("Super Nova camera program suppresses a published frame");
        }
        frames.push(Frame {
            eye: eye.position,
            focus: focus.position,
            cut,
        });
    }
}

/// Converts a native position to frame-local Bevy world units: `(x, -y, -z) * 0.01`.
fn bevy(native: &[i16; 3]) -> Vec3 {
    world_float(IVec3::from_array(native.map(i32::from)))
}

/// Returns the anchor at the world origin with world axes, valid from main counter 1.
pub(super) fn world() -> EffectAnchor {
    EffectAnchor::frame(WORLD, Vec3::ZERO)
}

/// Returns the world frame capture and the word camera for main counter 1.
///
/// Each evaluated frame becomes a one-frame linear move of each lane, which
/// lands on the evaluated coordinate. A frame after a set word sets both lanes
/// and holds them for the frame instead, so the view cuts without
/// interpolation between rendered frames.
pub(super) fn start() -> Result<[EffectOperation; 2]> {
    let frames = evaluate()?;
    ensure!(
        frames.len() + 1 == usize::from(CAMERA_TICKS),
        "Super Nova camera program advances {} frames",
        frames.len()
    );
    let mut commands = Vec::with_capacity(frames.len() * 4 + 1);
    for frame in &frames {
        let (eye, focus) = (bevy(&frame.eye), bevy(&frame.focus));
        if frame.cut {
            commands.push(CameraCommand::focus(CameraMotion::Set(focus)));
            commands.push(CameraCommand::focus(CameraMotion::Hold(1)));
            commands.push(CameraCommand::eye(CameraMotion::Set(eye)));
            commands.push(CameraCommand::eye(CameraMotion::Hold(1)));
        } else {
            commands.push(CameraCommand::focus(CameraMotion::Linear {
                ticks: 1,
                target: focus,
            }));
            commands.push(CameraCommand::eye(CameraMotion::Linear {
                ticks: 1,
                target: eye,
            }));
        }
    }
    commands.push(CameraCommand::End);
    let camera = CameraProgramRecipe::new(Arc::from(commands), world(), false, CAMERA_TICKS)
        .context("Super Nova camera program is invalid")?;
    Ok([
        EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(WORLD),
            origin: EffectAnchor::INVOCATION,
            // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
            axes: Vec3::ZERO,
            heading: FrameHeading::Direction(Vec3::Z),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }),
        EffectOperation::WordCamera(camera),
    ])
}
