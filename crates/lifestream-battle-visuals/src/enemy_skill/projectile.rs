//! Simulates the curved Laser and Matra projectiles in native integer units.
//!
//! A projectile keeps a base position that first moves away from the source
//! along a random perpendicular, then turns toward a random point near the
//! target. Its visible point adds a sine offset to the base position. The
//! definitions run every flight at age 0 and draw the visible points as
//! trails.
//!
//! | Stage | Work on each frame |
//! | --- | --- |
//! | Outward | Moves the base along the perpendicular; the visible point swings back along the flight direction. |
//! | Inward | Moves the base toward the destination with growing speed and sine amplitude. |
//! | Extended | Laser only: flies on for 11 more frames after an accepted overshoot. |
//!
//! Positions use native axes with negative-up Y. Directions are Q12 vectors.
//! Base positions, destinations, visible points and the per-frame products
//! that move them are signed 16-bit words, so they wrap past `±0x8000`.

use crate::native::{turn_axis_q12, wrap};
use bevy::prelude::*;

use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Trig, Q12};
use rand::{rngs::SmallRng, RngExt};

/// Defines the motion constants that differ between Laser and Matra.
pub(super) struct FlightRules {
    /// Divisor of the source radius that gives the outward speed in native units per frame.
    pub outward_divisor: i32,
    /// Sine phase step of the outward swing in `0x1000` units per turn.
    pub swing_step: i32,
    /// Last projectile age of the outward stage.
    pub turn_age: i32,
    /// Inward start speed in native units per frame.
    pub speed: i32,
    /// Inward acceleration base and random modulus, in native units per frame squared.
    pub acceleration: (i32, i32),
    /// Amplitude growth base and random modulus, in native units per frame.
    pub growth: (i32, i32),
    /// Exclusive bound of the random amplitude bonus added at the turn; one adds none.
    pub bonus: i32,
    /// Base of the phase step decrement; a random value in `0..=7` is added.
    pub decrement: i32,
    /// Reports whether arrivals can start the Laser overshoot.
    pub overshoot: bool,
}

/// Holds the state shared by every projectile of a cast.
pub(super) struct FlightShared {
    /// Native source point.
    pub source: IVec3,
    /// Source radius in native units, positive.
    pub source_radius: i32,
    /// Number of arrivals detected so far.
    pub arrivals: i32,
    /// Number of accepted Laser overshoots.
    pub overshoots: i32,
    /// Reports whether the target is the acting actor.
    pub self_target: bool,
}

/// Lists the stages of a projectile flight.
#[derive(Clone, PartialEq)]
enum Stage {
    /// Moves away from the source.
    Outward,
    /// Moves toward the destination.
    Inward,
    /// Flies on after an accepted overshoot; holds the overshoot frames counted so far.
    Extended(i32),
    /// Has stopped moving.
    Done,
}

/// Simulates a projectile and records its visible points.
pub(super) struct Flight {
    stage: Stage,
    /// Base position in native units.
    base: IVec3,
    /// Destination in native units.
    destination: IVec3,
    /// Q12 source-to-destination direction at birth.
    direction: IVec3,
    /// Q12 perpendicular that carries the sine offset.
    perpendicular: IVec3,
    /// Q12 base-to-destination direction fixed at the turn.
    heading: IVec3,
    /// Speed in native units per frame.
    speed: i32,
    /// Sine amplitude in native units.
    amplitude: i32,
    /// Acceleration in native units per frame squared.
    acceleration: i32,
    /// Amplitude growth in native units per frame.
    growth: i32,
    /// Sine phase in `0x1000` units per turn.
    phase: i32,
    /// Phase step per frame.
    step: i32,
    /// Phase step decrement per frame.
    decrement: i32,
    /// Squared base-to-destination distance of the previous frame.
    previous: i64,
    /// Squared distance below which the projectile arrives.
    threshold: i64,
    /// Visible points in native units, one per moving frame from age 0.
    pub points: Vec<IVec3>,
    /// Visible point at arrival when the flight ends with an impact.
    pub impact: Option<IVec3>,
    /// Shared arrival count after this projectile's arrival, if it arrived.
    pub arrival: Option<i32>,
    /// Projectile age of the arrival.
    pub arrival_age: Option<i32>,
}

/// Returns the squared length of `vector` and its Q12 normalization.
fn normalize(vector: IVec3) -> (i64, IVec3) {
    (
        vector.as_i64vec3().length_squared(),
        normalize_exact(vector).0,
    )
}

/// Returns the angle between Q12 unit vectors in `0x1000` units per turn and the Q12 rotation axis.
fn angle_axis(from: IVec3, to: IVec3) -> (i32, IVec3) {
    let from = from.as_dvec3() / 4096.0;
    let to = to.as_dvec3() / 4096.0;
    let cosine = from.dot(to).clamp(-1.0, 1.0);
    let angle = (cosine.acos() / Angle::RADIANS_PER_UNIT_F64) as i32;
    let axis = from.cross(to);
    if axis.length_squared() <= 0.0 {
        return (angle, IVec3::ZERO);
    }
    (angle, (axis.normalize() * 4096.0).as_ivec3())
}

/// Returns `(vector * factor) >> 12` for each component, narrowed to a signed 16-bit word.
fn scaled(vector: IVec3, factor: i32) -> IVec3 {
    wrap(Q12(factor).mul_ivec3(vector))
}

impl Flight {
    /// Starts a flight from the shared source toward a random point within `radius` of `center`.
    ///
    /// Each destination axis adds `random % 2r - r`; the arrival threshold is `(r >> 1)^2`.
    pub(super) fn new(
        rules: &FlightRules,
        shared: &FlightShared,
        center: IVec3,
        radius: i32,
        random: &mut SmallRng,
    ) -> Self {
        let radius = radius.max(1);
        let destination = wrap(
            center
                + IVec3::new(
                    random.random_range(0..radius * 2) - radius,
                    random.random_range(0..radius * 2) - radius,
                    random.random_range(0..radius * 2) - radius,
                ),
        );
        let difference = destination - shared.source;
        let raw = IVec3::new(
            -difference.z - difference.y,
            difference.x - difference.z,
            difference.x + difference.y,
        );
        let (_, direction) = normalize(difference);
        let (_, perpendicular) = normalize(raw);
        let perpendicular = turn_axis_q12(perpendicular, direction, random.random_range(0..0x1000));
        let source_radius = shared.source_radius;
        Self {
            stage: Stage::Outward,
            base: shared.source,
            destination,
            direction,
            perpendicular,
            heading: IVec3::ZERO,
            speed: source_radius / rules.outward_divisor.max(1),
            amplitude: source_radius + (source_radius >> 1),
            acceleration: 0,
            growth: 0,
            phase: 0,
            step: 0,
            decrement: 0,
            previous: 0,
            threshold: i64::from(radius >> 1).pow(2),
            points: Vec::new(),
            impact: None,
            arrival: None,
            arrival_age: None,
        }
    }

    /// Reports whether the flight still moves.
    pub(super) fn moving(&self) -> bool {
        self.stage != Stage::Done
    }

    /// Advances the flight by its frame at projectile `age` and records the visible point.
    ///
    /// Callers step the cast's flights in birth order on each frame, because
    /// arrivals and overshoots update the shared counters.
    pub(super) fn step(
        &mut self,
        age: i32,
        rules: &FlightRules,
        shared: &mut FlightShared,
        random: &mut SmallRng,
    ) {
        match self.stage {
            Stage::Outward => {
                self.base = wrap(self.base + scaled(self.perpendicular, self.speed));
                let offset = Trig::F64Round
                    .sin(Angle((age + 1) * rules.swing_step))
                    .mul(self.amplitude);
                self.points
                    .push(wrap(self.base + scaled(-self.direction, offset)));
                if age == rules.turn_age {
                    self.turn(rules, random);
                }
            }
            Stage::Inward | Stage::Extended(_) => self.inward(age, rules, shared, random),
            Stage::Done => {}
        }
    }

    /// Prepares the inward stage on the frame after the outward stage.
    fn turn(&mut self, rules: &FlightRules, random: &mut SmallRng) {
        self.stage = Stage::Inward;
        self.speed = rules.speed;
        self.acceleration = rules.acceleration.0 + random.random_range(0..rules.acceleration.1);
        self.growth = rules.growth.0 + random.random_range(0..rules.growth.1);
        // The new heading and the stored distance use the base position at the turn.
        let (distance, heading) = normalize(self.destination - self.base);
        self.heading = heading;
        self.previous = distance;
        let (angle, axis) = angle_axis(self.direction, heading);
        self.perpendicular = turn_axis_q12(self.perpendicular, axis, angle);
        self.amplitude = (angle >> 1) + angle * 2 + random.random_range(0..rules.bonus.max(1));
        self.step = 4096 / (random.random_range(0..8) + 10);
        self.phase = self.step;
        self.decrement = rules.decrement + random.random_range(0..8);
    }

    /// Moves the base toward the destination and detects the arrival.
    fn inward(
        &mut self,
        age: i32,
        rules: &FlightRules,
        shared: &mut FlightShared,
        random: &mut SmallRng,
    ) {
        self.base = wrap(self.base + scaled(self.heading, self.speed));
        let offset = Trig::F64Round.sin(Angle(self.phase)).mul(self.amplitude);
        let visible = wrap(self.base + scaled(self.perpendicular, offset));
        self.points.push(visible);
        self.speed += self.acceleration;
        self.amplitude += self.growth;
        self.phase += self.step;
        self.step -= self.decrement;
        if let Stage::Extended(frames) = self.stage {
            let frames = frames + 1;
            self.stage = if frames > 11 {
                Stage::Done
            } else {
                Stage::Extended(frames)
            };
            return;
        }
        let (distance, _) = normalize(self.destination - self.base);
        if distance < self.threshold || self.previous < distance {
            shared.arrivals += 1;
            self.arrival = Some(shared.arrivals);
            self.arrival_age = Some(age);
            if rules.overshoot && shared.overshoots < 4 {
                // A self-target resets the overshoot count and tests random & 3.
                let roll = if shared.self_target {
                    shared.overshoots = 0;
                    random.random_range(0..4)
                } else {
                    random.random_range(0..16)
                };
                if roll == 2 {
                    shared.overshoots += 1;
                    self.acceleration <<= 1;
                    self.stage = Stage::Extended(1);
                    return;
                }
            }
            self.stage = Stage::Done;
            self.impact = Some(visible);
        }
        self.previous = distance;
    }
}
