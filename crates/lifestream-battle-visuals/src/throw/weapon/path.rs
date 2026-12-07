//! Computes the per-frame model poses, result cues and spear trail paths of a Throw motion.
//!
//! The paths follow the original integer rules in native battle units. A motion
//! reads the source and recipient points, the source's facing and the recipient
//! size once at age 0 and returns every draw of every model. The caller converts
//! the draws to mesh clips; nothing here starts operations.
//!
//! # Native rules
//!
//! - Positions are signed 16-bit words; additions wrap like the original's.
//! - The flight direction is the source-to-recipient vector normalized to Q12
//!   (`0x1000` is 1.0) with truncation. Its magnitude is the truncated square root
//!   of the truncated squared length. Each family divides the magnitude into a
//!   speed; the velocity is `speed * direction >> 12` per component.
//! - A model draws, then moves. Draw `a` of a model born on frame `b` shows on
//!   effect frame `b + a`.
//! - Arcing families lift the model by `(sin(phase) * amplitude >> 12) * m`
//!   native units, where `m = angle / 0xbe + 1` and `angle` is the angle between
//!   the flight direction and native `(0, 0, -0x1000)` turned by the source's
//!   yaw, in `0x1000` units per turn. Native -Y is up.
//! - A model's local offset `(0, 0, z)` turns with the model's rotation before
//!   it adds to the position.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. A native rotation
//! `R` acts in Bevy axes as `C * R * C` with `C = diag(1, -1, -1)`; this is a
//! half turn about X, so axis-angle rotations keep their angle and Euler angles
//! about Y and Z change sign.

use crate::native::{word, wrap};

use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use bevy::prelude::*;
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use rand::{rngs::SmallRng, RngExt};
use std::f64::consts::PI;

/// Defines the number of draws of the main model of every family except shuriken motions 1 and 2.
const DRAWS: i32 = 31;

/// Selects a family's path rules.
#[derive(Clone, Copy, Debug)]
pub(super) enum Motion {
    /// Sword: a quarter of the distance per frame for four frames.
    Sword,
    /// Gun-arm motion 0: a twelfth per frame with a 400-unit arc that follows the path.
    GunArmArc,
    /// Gun-arm motion 1: an eighteenth per frame with a 600-unit arc and tumbling.
    GunArmTumble,
    /// Staff motion 0: a sixth per frame for six frames.
    StaffStraight,
    /// Staff motion 1: a fifth per frame, yawing and climbing after frame 5.
    StaffSpin,
    /// Spear motion 0: a tenth per frame for ten frames with a 300-unit arc.
    SpearArc,
    /// Spear motion 1: a fifth per frame for five frames.
    SpearStraight,
    /// Spear motion 2: three sevenths per frame through the recipient, with two spiral trails.
    SpearThrough,
    /// Shuriken motion 0: a sixth per frame, yawing.
    ShurikenStraight,
    /// Shuriken motion 1: out a quarter per frame for twelve frames, then back.
    ShurikenReturn,
    /// Shuriken motion 2: a short lead throw and seven copies around the recipient.
    ShurikenBurst,
    /// Megaphone: a twentieth per frame with a 700-unit arc and tumbling.
    Megaphone,
    /// Gun: a sixteenth per frame with a 500-unit arc and tumbling.
    Gun,
}

/// Supplies the native inputs that a motion captures at age 0.
pub(super) struct Inputs {
    /// Source point in native units.
    pub source: IVec3,
    /// Recipient point in native units.
    pub target: IVec3,
    /// Q12 native `(0, 0, -0x1000)` turned by the source's yaw.
    pub reference: IVec3,
    /// Recipient size in native units; zero disables the shuriken copies' jitter.
    pub size: i32,
}

/// Stores a model draw.
pub(super) struct Draw {
    /// Native position before the local offset, including the arc lift.
    pub position: IVec3,
    /// Model rotation in Bevy world axes.
    pub rotation: Quat,
    /// Native local Z offset that turns with [`Draw::rotation`].
    pub offset: i32,
    /// Selects the additive second model half instead of the opaque first half.
    pub second: bool,
    /// Q12 fade word: the model's RGB scales by `max(255 - (fade >> 4), 0) / 255`.
    pub fade: i32,
}

/// Stores the consecutive draws of a model.
pub(super) struct Track {
    /// Effect frame of the first draw.
    pub birth: u32,
    /// Draws in frame order.
    pub draws: Vec<Draw>,
}

/// Stores a sound or result reveal on an effect frame.
pub(super) struct Cue {
    /// Effect frame of the cue.
    pub age: u32,
    /// Sound played at the recipient point.
    pub sound: u16,
    /// Reveals the recipient's result with the sound.
    pub reveal: bool,
}

/// Stores the spear path that the spiral trails follow.
pub(super) struct TrailPath {
    /// Native spear position before draw `a`, for `a` in `0..=31`, without offsets.
    pub points: Vec<IVec3>,
    /// Q12 native flight direction.
    pub direction: IVec3,
}

/// Stores every draw, cue and trail path of a throw.
pub(super) struct Plan {
    /// Models in birth order.
    pub tracks: Vec<Track>,
    /// Sounds and the result reveal.
    pub cues: Vec<Cue>,
    /// Spear motion 2 path; absent for other motions.
    pub trail: Option<TrailPath>,
}

/// Adds `count` steps of `step` to `start` with 16-bit wrapping.
fn advance(start: IVec3, step: IVec3, count: i32) -> IVec3 {
    wrap(start.wrapping_add(step.wrapping_mul(IVec3::splat(count))))
}

/// Returns the [`normalize_q12`] vector of `vector` and its magnitude.
///
/// The magnitude is the `f32` square root of the truncated squared length,
/// truncated toward zero. A zero vector returns zero for both.
pub(super) fn normalize(vector: IVec3) -> (IVec3, i32) {
    let (direction, squared) = normalize_exact(vector);
    (direction, (squared as f32).sqrt() as i32)
}

/// Returns the Q12 velocity `speed * direction >> 12`, wrapped to 16-bit words.
fn velocity(speed: i32, direction: IVec3) -> IVec3 {
    wrap(Q12Vec3(direction).scale_wrapping(speed))
}

/// Returns the angle between two Q12 vectors in `0x1000` units per turn, truncated.
///
/// The cross product's length and the dot product are Q12 integers; the angle
/// is `atan2(|cross|, dot)`.
fn angle(left: IVec3, right: IVec3) -> i32 {
    let cross = Q12Vec3(left).to_vec3().cross(Q12Vec3(right).to_vec3()) * 4096.0;
    let cross = cross.as_ivec3();
    let squared = Q12Vec3(cross).dot_wrapping(cross);
    let sine = Q12::from_f64_trunc(f64::from(Q12(squared).to_f32().sqrt())).0;
    let dot = Q12Vec3(left).dot_wrapping(right);
    let degrees = f64::from(sine).atan2(f64::from(dot)) * 180.0 / PI;
    // 4096 / 360 = 11.377778 units per degree.
    (degrees as f32 * 11.377_778) as i32
}

/// Returns the arc multiplier `angle / 0xbe + 1` for a flight direction.
fn lift_scale(inputs: &Inputs, direction: IVec3) -> i32 {
    angle(inputs.reference, direction) / 0xbe + 1
}

/// Returns the arc lift `(sin(phase) * amplitude >> 12) * scale` in native units.
fn lift(phase: i32, amplitude: i32, scale: i32) -> i32 {
    Trig::DegreesTruncShifted
        .sin(Angle(phase))
        .mul_wrapping(amplitude)
        .wrapping_mul(scale)
}

/// Returns the Bevy rotation that turns native `(0, 0, -1)` onto a native vector.
///
/// Native `(0, 0, -1)` is Bevy `+Z`. A zero vector keeps the identity.
pub(super) fn align(direction: IVec3) -> Quat {
    let bevy = Vec3::new(direction.x as f32, -direction.y as f32, -direction.z as f32);
    match bevy.try_normalize() {
        Some(bevy) => Quat::from_rotation_arc(Vec3::Z, bevy),
        None => Quat::IDENTITY,
    }
}

/// Returns the model half and fade word of a model that switches on frame `from`.
///
/// From `from` on, the model draws its second half with fade `(age - from) * rate`.
fn late(age: i32, from: i32, rate: i32) -> (bool, i32) {
    if age >= from {
        (true, (age - from) * rate)
    } else {
        (false, 0)
    }
}

/// Builds a draw.
fn draw(position: IVec3, rotation: Quat, offset: i32, (second, fade): (bool, i32)) -> Draw {
    Draw {
        position,
        rotation,
        offset,
        second,
        fade,
    }
}

/// Builds a cue that reveals the result with `sound`.
fn reveal(age: u32, sound: u16) -> Cue {
    Cue {
        age,
        sound,
        reveal: true,
    }
}

/// Builds a cue that plays `sound`.
fn sound(age: u32, sound: u16) -> Cue {
    Cue {
        age,
        sound,
        reveal: false,
    }
}

/// Builds a plan with a model born on frame 0 and its cues.
fn single(draws: Vec<Draw>, cues: Vec<Cue>) -> Plan {
    Plan {
        tracks: vec![Track { birth: 0, draws }],
        cues,
        trail: None,
    }
}

impl Motion {
    /// Computes the motion's draws and cues from the age-0 inputs.
    ///
    /// Random X and Z angle steps, the gun-arm's return step and the shuriken
    /// copies' jitter, speed and X angles come from `random`.
    pub(super) fn plan(&self, inputs: &Inputs, random: &mut SmallRng) -> Plan {
        let (direction, magnitude) = normalize(inputs.target - inputs.source);
        match self {
            Self::Sword => straight(inputs, direction, magnitude / 4, 4, 0x17c, (22, 0x200))
                .with(vec![reveal(4, 0x12)]),
            Self::StaffStraight => {
                straight(inputs, direction, magnitude / 6, 6, 0x17c, (22, 0x200))
                    .with(vec![reveal(6, 0x32)])
            }
            Self::SpearStraight => {
                straight(inputs, direction, magnitude / 5, 5, 0x1a4, (22, 0x200))
                    .with(vec![reveal(5, 0x156)])
            }
            Self::SpearThrough => {
                let step = velocity(magnitude.wrapping_mul(3) / 7, direction);
                let mut plan = straight(
                    inputs,
                    direction,
                    magnitude.wrapping_mul(3) / 7,
                    DRAWS,
                    0x1a4,
                    (12, 0xe3),
                )
                .with(vec![reveal(6, 0x156)]);
                plan.trail = Some(TrailPath {
                    points: (0..=DRAWS)
                        .map(|age| advance(inputs.source, step, age))
                        .collect(),
                    direction,
                });
                plan
            }
            Self::GunArmArc => gun_arm_arc(inputs, direction, magnitude, random),
            Self::GunArmTumble => single(
                tumble(
                    inputs,
                    direction,
                    magnitude / 18,
                    (0x71, -600, 18),
                    0x50,
                    (24, 0x2aa),
                    random,
                ),
                vec![reveal(18, 0x1e4)],
            ),
            Self::Megaphone => single(
                tumble(
                    inputs,
                    direction,
                    magnitude / 20,
                    (0x66, -700, 20),
                    0,
                    (26, 0x400),
                    random,
                ),
                vec![reveal(21, 0xe1)],
            ),
            Self::Gun => single(
                tumble(
                    inputs,
                    direction,
                    magnitude / 16,
                    (0x80, -500, 16),
                    0,
                    (22, 0x200),
                    random,
                ),
                vec![reveal(17, 0x112)],
            ),
            Self::StaffSpin => staff_spin(inputs, direction, magnitude),
            Self::SpearArc => spear_arc(inputs, direction, magnitude),
            Self::ShurikenStraight => {
                let step = velocity(magnitude.wrapping_mul(2) / 12, direction);
                let draws = (0..DRAWS)
                    .map(|age| {
                        let rotation =
                            align(direction) * euler_yxz(IVec3::new(0, 700 * age, -0x400));
                        draw(
                            advance(inputs.source, step, age),
                            rotation,
                            0,
                            late(age, 22, 0x200),
                        )
                    })
                    .collect();
                single(draws, vec![reveal(7, 0x159)])
            }
            Self::ShurikenReturn => {
                let step = velocity(magnitude.wrapping_mul(3) / 12, direction);
                // Draws 0..=24; the model moves out after draws 0..=11 and back after draws 12..=23.
                let draws = (0..25)
                    .map(|age| {
                        let out = advance(inputs.source, step, age.min(12));
                        let position = advance(out, step, -(age - 12).clamp(0, 12));
                        let rotation =
                            align(direction) * euler_yxz(IVec3::new(0, 700 * age, -0x400));
                        draw(position, rotation, 0, (false, 0))
                    })
                    .collect();
                single(draws, vec![sound(6, 0x159), reveal(20, 0x159)])
            }
            Self::ShurikenBurst => shuriken_burst(inputs, direction, random),
        }
    }
}

impl Plan {
    /// Appends cues to the plan.
    fn with(mut self, cues: Vec<Cue>) -> Self {
        self.cues.extend(cues);
        self
    }
}

/// Builds a straight flight that moves after draws `0..moves` and then holds.
///
/// The model faces the flight direction with local offset `(0, 0, offset)` and
/// switches to its second half on frame `switch.0` with fade rate `switch.1`.
fn straight(
    inputs: &Inputs,
    direction: IVec3,
    speed: i32,
    moves: i32,
    offset: i32,
    switch: (i32, i32),
) -> Plan {
    let step = velocity(speed, direction);
    let rotation = align(direction);
    let draws = (0..DRAWS)
        .map(|age| {
            draw(
                advance(inputs.source, step, age.min(moves)),
                rotation,
                offset,
                late(age, switch.0, switch.1),
            )
        })
        .collect();
    single(draws, Vec::new())
}

/// Builds a tumbling arc: gun-arm motion 1, the megaphone and the gun.
///
/// `arc` holds the phase step, the amplitude and the frame after whose draw the
/// phase restarts at zero. The X and Z Euler angles start at their random steps,
/// X in `180..=379` and Z in `160..=309`, and advance after every draw.
fn tumble(
    inputs: &Inputs,
    direction: IVec3,
    speed: i32,
    (phase_step, amplitude, reset): (i32, i32, i32),
    offset: i32,
    switch: (i32, i32),
    random: &mut SmallRng,
) -> Vec<Draw> {
    let step = velocity(speed, direction);
    let scale = lift_scale(inputs, direction);
    let x_step = 180 + random.random_range(0..200);
    let z_step = 160 + random.random_range(0..150);
    (0..DRAWS)
        .map(|age| {
            // The phase starts at its step and restarts at zero after the reset draw.
            let phase = if age <= reset {
                phase_step * (age + 1)
            } else {
                phase_step * (age - reset - 1)
            };
            let position =
                advance(inputs.source, step, age) + IVec3::new(0, lift(phase, amplitude, scale), 0);
            let angles = IVec3::new(word(x_step * (age + 1)), 0, word(z_step * (age + 1)));
            draw(
                position,
                euler_xyz(angles),
                offset,
                late(age, switch.0, switch.1),
            )
        })
        .collect()
}

/// Builds gun-arm motion 0, which faces along its drawn path.
///
/// The phase steps `0xaa` from `0xaa`. Draws 0..=11 lift by the sine rule with
/// amplitude -400. From draw 12 the phase word itself is the lift: draw 12 uses
/// the stale phase `13 * 0xaa`, then the phase restarts at zero with a random
/// step of `-(60..=89)`. The model fades on its first half from frame 24.
fn gun_arm_arc(inputs: &Inputs, direction: IVec3, magnitude: i32, random: &mut SmallRng) -> Plan {
    let step = velocity(magnitude / 12, direction);
    let scale = lift_scale(inputs, direction);
    let rise = -(random.random_range(0..30) + 60);
    let mut previous = wrap(inputs.source - step);
    let draws = (0..DRAWS)
        .map(|age| {
            let lifted = match age {
                0..=11 => lift(0xaa * (age + 1), -400, scale),
                12 => 0xaa * 13,
                _ => rise * (age - 13),
            };
            let position = wrap(advance(inputs.source, step, age) + IVec3::new(0, lifted, 0));
            let (heading, _) = normalize(position - previous);
            previous = position;
            let fade = if age >= 24 { (age - 24) * 0x2aa } else { 0 };
            draw(position, align(heading), 0x50, (false, fade))
        })
        .collect();
    single(draws, vec![reveal(13, 0x1e4)])
}

/// Builds staff motion 1: a fifth per frame, yawing `800` per frame, climbing from frame 6.
///
/// After draw 5 and every later draw the model also moves by a vertical
/// velocity that starts at native -12 and grows by its arithmetic half each
/// time, with 16-bit wrapping.
fn staff_spin(inputs: &Inputs, direction: IVec3, magnitude: i32) -> Plan {
    let step = velocity(magnitude.wrapping_mul(2) / 10, direction);
    let mut position = inputs.source;
    let mut climb: i32 = -12;
    let mut draws = Vec::new();
    for age in 0..DRAWS {
        let rotation = align(direction) * euler_yxz(IVec3::new(0, word(800 * age), 0));
        draws.push(draw(position, rotation, 0, late(age, 6, 0xaa)));
        position = wrap(position + step);
        if age > 4 {
            position.y = word(position.y + climb);
            climb = word(climb + (climb >> 1));
        }
    }
    single(draws, vec![reveal(5, 0x32)])
}

/// Builds spear motion 0: a tenth per frame for ten frames with a 300-unit arc.
///
/// The phase steps `0xcc` from `0xcc` and stops with the model after draw 9.
/// The model faces along its drawn path.
fn spear_arc(inputs: &Inputs, direction: IVec3, magnitude: i32) -> Plan {
    let step = velocity(magnitude / 10, direction);
    let scale = lift_scale(inputs, direction);
    let mut previous = wrap(inputs.source - step);
    let mut heading = direction;
    let draws = (0..DRAWS)
        .map(|age| {
            let moved = age.min(10);
            let position = wrap(
                advance(inputs.source, step, moved)
                    + IVec3::new(0, lift(0xcc * (moved + 1), -300, scale), 0),
            );
            // The previous point stops updating with the model, so the heading holds.
            if age < 10 {
                heading = normalize(position - previous).0;
                previous = position;
            }
            draw(position, align(heading), 0x1a4, late(age, 22, 0x200))
        })
        .collect();
    single(draws, vec![reveal(11, 0x156)])
}

/// Builds shuriken motion 2: a lead model and seven copies around the recipient.
///
/// The lead moves native 300 along the flight direction per frame, turns about X
/// by `700` per frame and draws frames 0..=4, fading on its second half from
/// frame 2. Frames 7..=13 each birth a copy at the recipient point plus a jitter
/// of `-size..size` per axis, moved back four steps of a random speed in
/// `300..=449`. A copy's X angle starts in `300..=499` and steps `400..=699`.
/// It moves and turns after draws 0..=3, plays sound `0x159` after draw 4 and
/// draws through frame 29: lifetime `29 - birth`.
fn shuriken_burst(inputs: &Inputs, direction: IVec3, random: &mut SmallRng) -> Plan {
    let rotation = align(direction);
    let lead_step = velocity(300, direction);
    let lead = (0..5)
        .map(|age| {
            draw(
                advance(inputs.source, lead_step, age),
                rotation * euler_yxz(IVec3::new(700 * age, 0, 0)),
                0,
                late(age, 2, 0x200),
            )
        })
        .collect();
    let mut tracks = vec![Track {
        birth: 0,
        draws: lead,
    }];
    let mut cues = vec![reveal(26, 0x155)];
    for birth in 7..14 {
        let size = inputs.size;
        let mut jitter = || {
            if size > 0 {
                random.random_range(0..size.saturating_mul(2)) - size
            } else {
                0
            }
        };
        let offset = IVec3::new(jitter(), jitter(), jitter());
        let speed = 300 + random.random_range(0..150);
        let step = velocity(speed, direction);
        let start = advance(wrap(inputs.target + offset), step, -4);
        let angle = 300 + random.random_range(0..200);
        let turn = 400 + random.random_range(0..300);
        let lifetime = 29 - birth;
        let draws = (0..=lifetime)
            .map(|age| {
                let moved = age.min(4);
                let half = if age < 4 {
                    (true, 0x1000 - age * 0x400)
                } else if age >= lifetime - 4 {
                    (true, (age - (lifetime - 4)) * 0x400)
                } else {
                    (false, 0)
                };
                let x = word(angle + turn * moved);
                draw(
                    advance(start, step, moved),
                    rotation * euler_yxz(IVec3::new(x, 0, 0)),
                    0,
                    half,
                )
            })
            .collect();
        tracks.push(Track {
            birth: birth as u32,
            draws,
        });
        cues.push(sound(birth as u32 + 4, 0x159));
    }
    Plan {
        tracks,
        cues,
        trail: None,
    }
}
