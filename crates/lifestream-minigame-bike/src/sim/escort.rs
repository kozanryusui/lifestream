//! Drives the truck and the boss bike and builds their poses.
//!
//! Both wander inside their distance range; the boss bike steers toward the
//! truck. In the course end sequence both follow paths and then stop.

use super::{
    actor::{ActorState, Body, BossBrain, Driver, TruckBrain},
    road::Road,
    sound::Sounds,
};
use lifestream_fixed::Angle;

use rand::{Rng, RngExt};

/// Chance per frame in 1/4096 units that the boss bike starts a move.
const BOSS_MOVE_CHANCE: i32 = 0x100;
/// Boss bike acceleration per frame while moving.
const BOSS_ACCEL: i32 = 0xfa;
/// Longest boss bike move in frames.
const BOSS_MOVE_FRAMES: i32 = 0x1e;
/// Model id of the first boss exhaust fire frame; frames count down from it.
const BOSS_FIRE_MODEL: u8 = 0xb1;
/// Node that shows the boss exhaust fire.
const BOSS_FIRE_NODE: usize = 1;

/// Updates the truck's motion for a frame.
pub(crate) fn steer_truck(truck: &mut Driver<TruckBrain>, rng: &mut impl Rng) {
    let Driver { actor, brain } = truck;
    let body = &mut actor.body;
    if let Some(path) = &mut body.path {
        if !path.finished() {
            path.drive(&mut body.x, &mut body.z);
        }
        return;
    }
    if brain.stop != 0 {
        brain.accel = 0;
    }
    if let Some(heading) = body.range_heading() {
        brain.wander = 1;
        brain.heading = heading;
    }
    if brain.wander == 0 {
        if rng.random_range(0..0x1000) < brain.wander_chance {
            brain.wander = 10;
            brain.heading = rng.random_range(0..0x1000);
            body.vx = (body.vx << 3) / 10;
            body.vz = (body.vz << 3) / 10;
        }
    } else {
        // The truck moves before it damps, unlike the bikes.
        brain.wander -= 1;
        body.push(brain.heading, brain.accel);
        body.x += body.vx;
        body.z += body.vz;
        body.vx = (body.vx << 3) / 10;
        body.vz = (body.vz << 3) / 10;
    }
}

/// Updates the boss bike's motion for a frame.
pub(crate) fn steer_boss(
    boss: &mut Driver<BossBrain>,
    truck: &Body,
    sounds: &mut Sounds,
    rng: &mut impl Rng,
) {
    let Driver { actor, brain } = boss;
    let body = &mut actor.body;
    if let Some(path) = &mut body.path {
        if !path.finished() {
            path.drive(&mut body.x, &mut body.z);
        }
        if brain.anim != 0 {
            actor.look.vehicle_frame(0, (brain.anim >> 2) % 11);
        }
        return;
    }
    brain.fire.ignite(sounds, rng);
    if let Some(heading) = body.range_heading() {
        brain.wander = 1;
        brain.heading = heading;
    }
    if brain.wander == 0 {
        if rng.random_range(0..0x1000) < BOSS_MOVE_CHANCE {
            brain.heading = body.angle_to(truck);
            brain.wander = rng.random_range(0..=BOSS_MOVE_FRAMES);
        }
    } else {
        brain.wander -= 1;
        body.push(brain.heading, BOSS_ACCEL);
    }
    body.damp_and_move();
}

/// Builds the truck's pose and animations.
pub(crate) fn pose_truck(truck: &mut Driver<TruckBrain>, road: &Road, course: i32) {
    let Driver { actor, brain } = truck;
    let look = &mut actor.look;
    let (mut placement, turn) = actor.body.road_turn(road, course);
    if let ActorState::Hit { frames } = &mut actor.state {
        let left = *frames;
        *frames -= 1;
        // The last frame draws the count after the decrement, `0x12 - (-1)`.
        let drawn = 0x12 - *frames;
        if left == 0 {
            actor.state = ActorState::Active;
        }
        look.vehicle_frame(3, drawn);
    }
    if brain.stop > 1 {
        if brain.stop > 2 {
            brain.stop -= 1;
        }
        look.vehicle_frame(2, 0x31 - brain.stop);
        look.rider_frame(1, 0x31 - brain.stop);
    }
    placement.angles.roll += (-Angle(turn).wrap_half().0) >> 1;
    look.placement = placement;
}

/// Builds the boss bike's pose and its exhaust fire.
pub(crate) fn pose_boss(boss: &mut Driver<BossBrain>, road: &Road, course: i32) {
    let Driver { actor, brain } = boss;
    let body = &actor.body;
    actor.look.placement = road.placement(body.distance(course), body.x >> 8);
    brain
        .fire
        .show(&mut actor.look, BOSS_FIRE_MODEL, BOSS_FIRE_NODE);
}
