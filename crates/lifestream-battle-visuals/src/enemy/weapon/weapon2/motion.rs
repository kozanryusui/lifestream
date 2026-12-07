//! Simulates the WEAPON2 surface particles and the spiral of the selected party actors.
//!
//! Both follow the original's integer rules in native units. Particles live in
//! grid-local axes; spiral positions are native world X/Z.

use super::grid::{self, CENTER_Z};
use crate::native::{word, wrap};
use crate::random::{rand15, rand_mod};

use lifestream_fixed::{vector, Angle, Trig, Q12};

use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Defines the particle draw ages: ages `0..=14` draw and age 15 retires.
pub(super) const PARTICLE_AGES: i32 = 15;
/// Defines the first spiral age of the selected actors.
const SPIRAL_START: u16 = 15;
/// Defines the number of spiral ages: `15..=74`.
const SPIRAL_AGES: u16 = 60;
/// Defines the last staged age of the selected actors; age 90 restores and removes them.
const SELECTED_AGES: u16 = 90;

/// Holds a surface particle in grid-local native axes.
#[derive(Clone)]
pub(super) struct Particle {
    /// Native grid-local position, narrowed to signed 16 bits after each move.
    pub position: IVec3,
    /// Native vertical speed per battle frame, negative upward.
    speed: i32,
    /// Particle age in battle frames.
    pub age: i32,
}

/// Rotates a native vector about native Y by a native angle, as a Q12 matrix does.
///
/// The matrix is `[[c, 0, s], [0, 1, 0], [-s, 0, c]]`; each product shifts by 12
/// and narrows to signed 16 bits.
fn turn(vector: IVec3, angle: i32) -> IVec3 {
    let (sin, cos) = TRIG.sin_cos(Angle(angle));
    let (x, z) = vector::rotate_xz(sin, cos, vector.x, vector.z);
    wrap(IVec3::new(x, vector.y, z))
}

/// Returns the emitter's Q8 birth budget of an emitter age.
///
/// The budget rises to `0x300` over ages `0..=29`, holds through 89 and falls
/// over ages `90..=119`. Births drain this age's budget in steps of 256, so a
/// fraction does not carry to the next age.
fn budget(age: i32) -> i32 {
    match age {
        0..=29 => Q12::ratio(age, 30).mul(0x300),
        30..=89 => 0x300,
        _ => Q12(0x1000 - Q12::ratio(age - 90, 30).0).mul(0x300),
    }
}

/// Starts the particles of an emitter age at the grid state of that age.
///
/// Each particle takes angle `r & 0xfff` and radius `A * (r & 0xfff) >> 12`,
/// X `sin * radius >> 12`, Z `cos * radius >> 12`, the receiver height under
/// that local point as Y and speed `-(200 + r % 100)`. The height sample
/// measures the local Z from the grid center's world Z, as the original does.
pub(super) fn emit(age: u16, random: &mut SmallRng, particles: &mut Vec<Particle>) {
    let state = grid::state(age);
    let mut budget = budget(i32::from(age));
    while budget > 0xff {
        budget -= 0x100;
        let angle = rand15(random) & 0xfff;
        let radius = Q12(rand15(random) & 0xfff).mul(state.amplitude);
        let x = word(TRIG.sin(Angle(angle)).mul(radius));
        let z = word(TRIG.cos(Angle(angle)).mul(radius));
        let y = word(grid::height(&state, x, z));
        particles.push(Particle {
            position: IVec3::new(x, y, z),
            speed: -(rand_mod(random, 100) + 200),
            age: 0,
        });
    }
}

/// Moves a drawn particle: Y adds the speed, the point turns by `0x80` about Y and the speed keeps `0xe00 / 0x1000`.
pub(super) fn advance(particle: &mut Particle) {
    let raised = IVec3::new(
        particle.position.x,
        word(particle.position.y + particle.speed),
        particle.position.z,
    );
    particle.position = turn(raised, 0x80);
    particle.speed = word(Q12(particle.speed).mul(0xe00));
    particle.age += 1;
}

/// Holds a selected actor's staged native position and yaw for each worker age.
pub(super) struct SpiralPose {
    /// Native world position: X/Z on the spiral, Y the saved height plus the receiver height.
    pub position: IVec3,
    /// Native yaw added to the saved facing, `0x1000` per turn.
    pub yaw: i32,
}

/// Computes the poses of the selected actors at worker ages `0..90` from their saved native positions.
///
/// Every age `1..=89` first sets Y to the saved Y plus the receiver height under
/// the actor's current X/Z. On ages `15..=74`, with `j = age - 15`,
/// `p = j * 0x1000 / 60` and `E = ease(p, -0x2ff)`, the shared yaw adds
/// `p * 256 >> 12` and the actor moves to the saved offset from the grid center
/// scaled by `0x1000 - E` and turned by the shared yaw. Ages `15..=89` add `0x100`
/// to the actor's yaw. The actors update in slot order, so each one turns the
/// shared yaw before the next one reads it.
pub(super) fn spirals(saved: &[IVec3]) -> Vec<Vec<SpiralPose>> {
    let mut shared = 0i32;
    let mut current: Vec<IVec3> = saved.to_vec();
    let mut yaws = vec![0i32; saved.len()];
    let mut poses: Vec<Vec<SpiralPose>> = saved
        .iter()
        .map(|position| {
            vec![SpiralPose {
                position: *position,
                yaw: 0,
            }]
        })
        .collect();
    for age in 1..SELECTED_AGES {
        let state = grid::state(age);
        for (index, start) in saved.iter().enumerate() {
            let (Some(position), Some(yaw), Some(track)) = (
                current.get_mut(index),
                yaws.get_mut(index),
                poses.get_mut(index),
            ) else {
                continue;
            };
            // The height reads the X/Z that the previous age left.
            position.y = word(start.y + grid::height(&state, position.x, position.z));
            if age >= SPIRAL_START {
                let step = i32::from(age - SPIRAL_START);
                if step < i32::from(SPIRAL_AGES) {
                    let phase = Q12::ratio(step, i32::from(SPIRAL_AGES)).0;
                    let eased = grid::ease(phase, -0x2ff);
                    shared = word(shared + Q12(0x100).mul(phase));
                    let offset = wrap(IVec3::new(
                        Q12(start.x).mul(0x1000 - eased),
                        0,
                        Q12(start.z - CENTER_Z).mul(0x1000 - eased),
                    ));
                    let turned = turn(offset, shared);
                    position.x = turned.x;
                    position.z = word(turned.z + CENTER_Z);
                }
                *yaw += 0x100;
            }
            track.push(SpiralPose {
                position: *position,
                yaw: *yaw,
            });
        }
    }
    poses
}
