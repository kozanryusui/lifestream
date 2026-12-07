//! Steers Cloud, runs his sword swing and builds his pose.
//!
//! The D-pad selects one of eight road-relative directions. Ok starts a swing
//! to one side and Switch a swing to the other side. While the course end
//! script runs, Cloud follows a path or steers to the right lane.

use super::{
    actor::{ActorState, Attachment, Driver, PlayerBrain},
    input::BikeInput,
    BikeSim,
};
use lifestream_fixed::{Angle, Trig};

use lifestream_formats::minigame::bike::BikeMode;
use lifestream_types::SoundChannel;
use rand::{Rng, RngExt};

/// Acceleration per frame while a direction is held.
const STEER_ACCEL: i32 = 0x658;
/// Swing length in frames.
const SWING_FRAMES: i32 = 0x1d;
/// Steering lean limit.
const STEER_LIMIT: i32 = 0x4400;
/// Displayed roll lean change per frame.
const ROLL_STEP: i32 = 0x30;
/// Model id of the first backfire frame; frames count down from it.
const BACKFIRE_MODEL: u8 = 0x8e;
/// Model id of the first spark frame; frames count up from it.
const SPARK_MODEL: u8 = 0x95;
/// Node that shows the sparks.
const SPARK_NODE: usize = 2;
/// Node that shows the backfire.
const BACKFIRE_NODE: usize = 3;

/// Selects the side of a swing hit check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwingSide {
    /// A swing started with Ok.
    Ok,
    /// A swing started with Switch.
    Switch,
}

/// Updates Cloud's motion for a frame.
///
/// Returns `true` in the frame in which Cloud reaches the end of his course
/// end path.
pub(crate) fn steer(
    cloud: &mut Driver<PlayerBrain>,
    input: &BikeInput,
    mode: &BikeMode,
    lean_limit: i32,
) -> bool {
    let Driver { actor, brain } = cloud;
    let body = &mut actor.body;
    if let Some(path) = &mut body.path {
        // Cloud leans into the path curve 8 points ahead and against his lateral motion.
        let ahead = path.sample(0x80000);
        let point = path.drive(&mut body.x, &mut body.z);
        brain.roll += (ahead.x - point.x) >> 1;
        brain.roll += (brain.path_x - point.x) * -4;
        if brain.path_x < point.x {
            brain.roll += ROLL_STEP * 2;
        }
        if point.x < brain.path_x {
            brain.roll -= ROLL_STEP * 2;
        }
        brain.roll = brain.roll.clamp(-lean_limit, lean_limit);
        brain.path_x = point.x;
        if path.finished() {
            body.path = None;
            actor.state = ActorState::Active;
            actor.look.visible_nodes = actor.look.visible_nodes.saturating_sub(1);
            brain.stop = 0x49;
            return true;
        }
        return false;
    }
    if brain.swing == 0 {
        if input.ok {
            brain.swing = -SWING_FRAMES;
        }
        if input.switch {
            brain.swing = SWING_FRAMES;
        }
    }
    let mut direction = input.direction();
    if actor.state == ActorState::Scripted {
        if body.x > 0xb400 {
            direction = Some(0x800);
        }
        if body.x < 0xa500 {
            direction = Some(0);
        }
    }
    if *mode == BikeMode::Story && brain.stop > 1 {
        body.x -= 0x600;
        body.z += 0x800;
    }
    if let Some(angle) = direction {
        body.push(angle, STEER_ACCEL);
    }
    body.damp_and_move();
    match direction {
        None => {
            if brain.steer > 0x3ff {
                brain.steer -= 0xc00;
            }
            if brain.steer < -0x3ff {
                brain.steer += 0xc00;
            }
            if brain.steer > -0x400 && brain.steer < 0x400 {
                brain.steer = 0;
            }
        }
        Some(angle) => {
            brain.steer = (brain.steer + (Trig::F64Round.cos(Angle(angle)).0 >> 1))
                .clamp(-STEER_LIMIT, STEER_LIMIT);
            body.lean_radius = (brain.steer >> 9).abs();
        }
    }
    false
}

impl BikeSim {
    /// Builds Cloud's pose and animations and returns the side of an active swing hit.
    ///
    /// The swing sounds use Cloud's engine volume.
    pub(super) fn pose_cloud(
        &mut self,
        input: &BikeInput,
        course: i32,
        rng: &mut impl Rng,
    ) -> Option<SwingSide> {
        let Driver { actor, brain } = &mut self.actors.cloud;
        let road = &self.road;
        let lean_limit = self.lean_limit;
        let hit_volume = self.cloud_volume;
        let sounds = &mut self.sounds;
        let look = &mut actor.look;
        let mut placement = road.placement(actor.body.distance(course), actor.body.x >> 8);
        if input.right && brain.roll < lean_limit {
            brain.roll += ROLL_STEP;
        }
        if input.left && -lean_limit < brain.roll {
            brain.roll -= ROLL_STEP;
        }
        if input.direction().is_none() {
            if ROLL_STEP < brain.roll {
                brain.roll -= ROLL_STEP;
            }
            if brain.roll < -ROLL_STEP {
                brain.roll += ROLL_STEP;
            }
            if -ROLL_STEP < brain.roll && brain.roll < ROLL_STEP {
                brain.roll = 0;
            }
        }
        let mut vehicle_shot = false;
        let mut swing_hit = None;
        if brain.swing != 0 {
            if brain.swing > 0 {
                brain.swing -= 1;
                look.rider_frame(2, SWING_FRAMES - brain.swing);
            } else {
                brain.swing += 1;
                look.rider_frame(3, brain.swing + SWING_FRAMES);
            }
            let striking = (brain.swing < -10 && brain.swing > -0x17)
                || (brain.swing > 10 && brain.swing < 0x14);
            if striking {
                sounds.volume(SoundChannel::Channel2, hit_volume);
                sounds.play(5, SoundChannel::Channel2, 0xe);
                sounds.tempo(SoundChannel::Channel2, 0);
                swing_hit = Some(if brain.swing < 0 {
                    SwingSide::Ok
                } else {
                    SwingSide::Switch
                });
            }
        }
        let lean = if brain.stop == 0 {
            brain.roll = brain.roll.clamp(-lean_limit, lean_limit);
            if rng.random_range(0..10) == 0 {
                brain.sparks = true;
            }
            brain.backfire.ignite(sounds, rng);
            brain.roll
        } else {
            if brain.stop > 1 {
                brain.stop -= 1;
            }
            vehicle_shot = true;
            look.rider_frame(6, 0x49 - brain.stop);
            look.vehicle_frame(1, 0x49 - brain.stop);
            0
        };
        placement.angles.roll += lean;
        let lean = if lean > -0x32 && lean < 0x32 { 0 } else { lean };
        let frame = ((lean >> 4) + 0x12 + (brain.steer >> 10)).clamp(1, 0x24);
        if lean != 0 && !vehicle_shot && brain.swing == 0 {
            look.rider_frame(1, frame);
        }
        look.placement = placement;
        brain.backfire.show(look, BACKFIRE_MODEL, BACKFIRE_NODE);
        if brain.sparks {
            brain.sparks = false;
            brain.spark_frame = (brain.spark_frame + 1) % 3;
            look.effects.push(Attachment {
                model: SPARK_MODEL + brain.spark_frame as u8,
                offset: look.node_offset(SPARK_NODE),
            });
        }
        swing_hit
    }
}

/// Returns whether an enemy in a direction lies in the strike arc of a swing.
///
/// `angle` is the road-relative angle from Cloud to the enemy in `0..0x1000`.
pub(crate) fn in_strike_arc(side: &SwingSide, angle: i32) -> bool {
    match side {
        SwingSide::Ok => (angle > 0 && angle < 900) || (angle > 0xe70 && angle < 0x1000),
        SwingSide::Switch => angle > 0x47c && angle < 0x990,
    }
}

/// Returns Cloud's roll lean limit for the next frame from his lateral offset.
///
/// The limit shrinks near the road edges: `0x200` in the middle, down to
/// `200` at the right edge and `0x28` at the left edge.
pub(crate) fn lean_limit(x: i32, half_width: i32) -> i32 {
    let right = half_width - x;
    if right < 0x8000 {
        (right * 0x138) / 0x8000 + 200
    } else if x + half_width < 0x8000 {
        ((x + half_width) * 0x1d8) / 0x8000 + 0x28
    } else {
        0x200
    }
}
