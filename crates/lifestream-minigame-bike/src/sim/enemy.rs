//! Spawns the enemy bikes, drives their AI and builds their poses.
//!
//! Enemies chase the truck. A hit makes an enemy stagger; a hit while its HP
//! is below `1` makes it crash, drop behind and leave the course. After the
//! course end event the enemies retreat.

use super::{
    actor::{ActorState, Body, Driver, EnemyBrain, EnemyType},
    road::Road,
};
use lifestream_fixed::Angle;

use rand::{Rng, RngExt};

/// Distance below which a light enemy flees from Cloud's swing, in world units.
const FLEE_DISTANCE: i32 = 500;
/// Distance below which an enemy leaves the course while retreating.
const RETREAT_END: i32 = -0x1389;

/// Returns the type of a new enemy.
pub(crate) fn random_type(rng: &mut impl Rng) -> EnemyType {
    match rng.random_range(0..3) {
        0 => EnemyType::Light,
        1 => EnemyType::Heavy,
        _ => EnemyType::Raider,
    }
}

/// Describes what the AI of an enemy sees in a frame.
pub(crate) struct Targets<'a> {
    /// Cloud's road coordinates.
    pub cloud: &'a Body,
    /// The truck's road coordinates.
    pub truck: &'a Body,
    /// Whether Cloud swings his sword.
    pub cloud_swinging: bool,
    /// World distance from the enemy to Cloud in the previous frame.
    pub cloud_distance: i32,
    /// Number of enemies spawned and not yet destroyed.
    pub alive: i32,
}

/// Updates the motion of an enemy and returns `true` when it leaves the course.
pub(crate) fn steer(
    enemy: &mut Driver<EnemyBrain>,
    targets: &Targets<'_>,
    rng: &mut impl Rng,
) -> bool {
    let Driver { actor, brain } = enemy;
    let body = &mut actor.body;
    if brain.retreat {
        brain.heading = 0xc00;
        body.push(0xc00, 4000);
        body.damp_and_move();
        return body.z <= RETREAT_END;
    }
    let staggered = matches!(actor.state, ActorState::Hit { .. });
    let to_truck = body.angle_to(targets.truck);
    let to_cloud = body.angle_to(targets.cloud);
    let mut speed;
    match brain.kind {
        EnemyType::Light => {
            speed = if staggered { 0 } else { 1000 };
            if (1..=3).contains(&targets.alive) {
                brain.heading = to_truck;
                speed = 1000;
            }
            if targets.cloud_distance < FLEE_DISTANCE && targets.cloud_swinging {
                speed = 0x514;
                brain.heading = to_cloud + 0x800;
            }
        }
        EnemyType::Heavy => {
            speed = if staggered { 0 } else { 800 };
            brain.heading = to_truck;
        }
        EnemyType::Raider => {
            speed = if staggered { 0 } else { 800 };
            if brain.harass == 0 && rng.random_range(0..100) == 0 {
                brain.harass = rng.random_range(0..90);
            }
            if brain.harass == 0 {
                brain.heading = to_truck;
            } else {
                brain.heading = to_cloud + 0x200;
                brain.harass -= 1;
            }
        }
    }
    if body.z < body.z_min {
        speed = 2000;
        brain.heading = 0x400;
    }
    body.push(brain.heading, speed);
    body.damp_and_move();
    body.z = body.z.min(body.z_max);
    false
}

/// Reports the events of an enemy pose update.
#[derive(Default)]
pub(crate) struct PoseOutcome {
    /// The crash ended and the enemy leaves the course.
    pub removed: bool,
    /// The crash emits a spark effect at the enemy placement.
    pub sparks: bool,
}

/// Builds the pose and animations of an enemy and reports crash events.
pub(crate) fn pose(enemy: &mut Driver<EnemyBrain>, road: &Road, course: i32) -> PoseOutcome {
    let actor = &mut enemy.actor;
    let look = &mut actor.look;
    let (mut placement, turn) = actor.body.road_turn(road, course);
    let lean = Angle(turn >> 1).wrap_half().0;
    placement.angles.roll += lean * 2;
    if lean != 0 {
        look.rider_frame(1, ((lean >> 4) + 9).clamp(1, 0x11));
    }
    let mut outcome = PoseOutcome::default();
    match &mut actor.state {
        ActorState::Hit { frames } => {
            let left = *frames;
            *frames -= 1;
            // The last frame draws the count after the decrement, `0x1c - (-1)`.
            let drawn = 0x1c - *frames;
            if left == 0 {
                actor.state = ActorState::Active;
            }
            look.rider_frame(2, drawn);
            look.vehicle_frame(1, drawn);
        }
        ActorState::Crash { frames, anim, fall } => {
            let left = *frames;
            *frames -= 1;
            outcome.removed = left == 0;
            look.rider_frame(*anim + 3, 0x3b - *frames);
            look.vehicle_frame(*anim + 2, 0x3b - *frames);
            *fall += 0x200;
            actor.body.z -= *fall;
            outcome.sparks = true;
        }
        ActorState::Active | ActorState::Scripted => {}
    }
    look.placement = placement;
    outcome
}

/// Reports the result of a hit on an enemy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HitOutcome {
    /// The enemy crashes.
    Destroyed,
    /// The enemy staggers.
    Staggered,
}

/// Applies a hit to an enemy.
///
/// A hit while the HP is below `1` starts the crash. Otherwise the HP drops
/// by the damage and the enemy staggers.
pub(crate) fn hit(enemy: &mut Driver<EnemyBrain>, damage: i32, rng: &mut impl Rng) -> HitOutcome {
    let Driver { actor, brain } = enemy;
    if brain.hp < 1 {
        actor.state = ActorState::Crash {
            frames: 0x3b,
            anim: rng.random_range(0..3),
            fall: 0,
        };
        actor.look.visible_nodes = actor.look.visible_nodes.saturating_sub(1);
        HitOutcome::Destroyed
    } else {
        brain.hp -= damage;
        actor.state = ActorState::Hit { frames: 0x1c };
        if let Some(rider) = &mut actor.look.rider {
            rider.flash = true;
        }
        HitOutcome::Staggered
    }
}
