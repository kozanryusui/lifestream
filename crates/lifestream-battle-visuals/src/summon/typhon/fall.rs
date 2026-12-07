//! Builds the fall of each hit recipient into the sky and its impact puffs.
//!
//! The recipients that the action hits start falling two battle frames apart
//! from age 320, in ascending actor order. A fall moves the recipient's native
//! Y; the view is upside down at that time, so the recipient drops on screen.
//!
//! Every frame the velocity loses 50 and Y adds it. When the recipient's top,
//! Y minus its model distance `s`, passes native -19999, Y clamps to
//! `s - 20000` and five `SMOKE_A` puffs start at native world Y -20000 around
//! the recipient: puff `i` lies at distance `s` and angle
//! `i * 0x333 + random % 0x333`. The first crossing sets the velocity to
//! `random % 200 + 200`; the second ends the fall and presents the
//! recipient's result. The recipient holds its last height until age 404.

use super::{smoke, FRAME};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::{
    recipe::{
        ScalarCurve, SpriteRecipe, StageCoincident, StageFollow, StageHinge, StageOrigin,
        StagePhase, StageRecipe, StageSelection,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::borrow::Cow;

/// Defines the invocation age of the first fall.
pub(super) const FALL_AGE: u32 = 320;

/// Defines the invocation age at which every recipient returns to its saved height.
pub(super) const RESTORE_AGE: u32 = 404;

/// Holds a recipient fall's staging, impact puffs and reveal age.
pub(super) struct Fall {
    /// Staging of the recipient from its start age through age 403.
    pub stage: StageRecipe,
    /// Impact puffs with their invocation ages.
    pub impacts: Vec<(u32, SpriteRecipe)>,
    /// Invocation age of the second crossing, which presents the result.
    pub reveal: Option<u32>,
}

/// Simulates the fall of a recipient that starts at invocation age `start`.
///
/// `placement` is the recipient's base placement in Bevy world units and
/// `extent` its model distance in Bevy world units. `frame` and `facing` are
/// frame 0's world position and rotation; the puffs use frame-local points.
/// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` at 0.01.
pub(super) fn fall(
    start: u32,
    placement: Vec3,
    extent: f32,
    frame: Vec3,
    facing: Quat,
    random: &mut SmallRng,
) -> Fall {
    let native = placement / BATTLE_SCALE;
    let size = (extent / BATTLE_SCALE) as i32;
    let birth = (-native.y) as i32;
    let mut height = birth;
    let mut velocity = 0;
    let mut crossings = 0;
    let mut impacts = Vec::new();
    let mut reveal = None;
    let ticks = RESTORE_AGE.saturating_sub(start);
    let mut phases = Vec::with_capacity(ticks as usize);
    for step in 0..ticks {
        let age = start + step;
        if crossings < 2 {
            velocity -= 50;
            height += velocity;
            if height - size < -19999 {
                height = size - 20000;
                for index in 0..5 {
                    let angle = index * 0x333 + random.random_range(0..0x333);
                    // World native (x, -20000, z) converts to Bevy (x, 200, -z) * 0.01.
                    let world = Vec3::new(
                        native.x + Trig::F32Trunc.sin(Angle(angle)).mul(size) as f32,
                        20000.0,
                        native.z - Trig::F32Trunc.sin(Angle(angle + 0x400)).mul(size) as f32,
                    ) * BATTLE_SCALE;
                    let point = facing.inverse() * (world - frame);
                    impacts.push((age, smoke::impact(point, random)));
                }
                crossings += 1;
                if crossings == 1 {
                    velocity = random.random_range(0..200) + 200;
                } else {
                    reveal = Some(age);
                }
            }
        }
        phases.push(StagePhase {
            ticks: 1,
            angle: ScalarCurve::ZERO,
            // Native -Y converts to a Bevy slide along +Y at 0.01.
            slide: ScalarCurve {
                start: -((height - birth) as f32) * BATTLE_SCALE,
                linear: 0.0,
                quadratic: 0.0,
            },
            ..StagePhase::HOLD
        });
    }
    Fall {
        stage: StageRecipe {
            selection: StageSelection::Recipient,
            coincident: StageCoincident::Exclude,
            follow: StageFollow::Off,
            anchor: FRAME,
            origin: StageOrigin::Birth,
            rotation: Quat::IDENTITY,
            hinge: StageHinge {
                slide_axis: Vec3::Y,
                ..StageHinge::DEFAULT
            },
            phases: Cow::Owned(phases),
        },
        impacts,
        reveal,
    }
}
