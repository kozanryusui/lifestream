//! Advances the Midgar Zolom's marsh pursuit and retained trail.
//!
//! The scene owns the controller. A contact requests stock system event 7 once.
//! Battle requests record victory until battle gameplay is implemented.

mod load;
mod plugin;
mod presentation;

pub(crate) use load::{load, ZolomAssets};
pub(crate) use plugin::ZolomPlugin;

use crate::model::WorldModel;
use crate::{
    angle,
    session::WorldSimulation,
    terrain::{TerrainAccess, TerrainType, WorldTerrain},
    vm::WorldRuntime,
};
use lifestream_app::game::GameRandom;

use bevy::prelude::*;
use log::error;
use rand::RngExt;
use std::f32::consts::TAU;
use std::ops::RangeInclusive;

/// World X origin for the Zolom's local marsh coordinates, from `0x34000`.
const ORIGIN_X: f32 = 212992.0;
/// World Z origin for the Zolom's local marsh coordinates, from `0x20000`.
const ORIGIN_Z: f32 = 131072.0;
/// World X boundary `0x36000` east of which a swamp entry counts as the east side.
const ENTRY_SIDE_X: f32 = 221184.0;
/// World Z boundary `0x23a98` selecting the initial trail side.
const INITIAL_SIDE_Z: f32 = 146072.0;
/// World X pursuit range from `0x30000..=0x3ffff`.
const PURSUIT_X: RangeInclusive<f32> = 196608.0..=262143.0;
/// World Z pursuit range from `0x1c000..=0x2bfff`.
const PURSUIT_Z: RangeInclusive<f32> = 114688.0..=180223.0;
/// Number of native eight-byte trail records.
const TRAIL_SAMPLES: usize = 48;

/// Retains physical position and orientation for an authored trail tile.
#[derive(Clone, Copy)]
pub(super) struct ZolomTrailSample {
    /// World position, with X and Z on the wrapping terrain plane.
    pub position: Vec3,
    /// Ground-plane yaw in radians recorded with this sample.
    pub heading: f32,
}

/// Holds Zolom pursuit state and terrain-sampled trail positions for the active scene.
/// Scripts enable pursuit; the late fixed phase advances it and presentation draws the trail.
#[derive(Resource, Default)]
pub(crate) struct Zolom {
    /// Whether scripts permit the marsh pursuit to advance.
    pub enabled: bool,
    /// Whether the next fixed tick starts a fresh trail.
    pub reset_pending: bool,
    /// Trail positions in world units and ground-plane yaw in radians.
    pub trail: Vec<ZolomTrailSample>,
    /// Next ring position to receive a head sample.
    pub next: usize,
    /// Head direction in radians.
    heading: f32,
    /// Remaining wander interval in 30 Hz ticks; the step that reaches zero or below draws a new one.
    wander: i16,
    /// Heading change in native `0x1000`-per-turn units that every tick adds after the step.
    drift: i16,
    /// Controlled terrain from the preceding tick, retained for the swamp-entry edge.
    previous_terrain: Option<TerrainType>,
    /// Controlled model from the preceding tick; a model change hides that tick's edge.
    previous_model: Option<WorldModel>,
}

/// Advances eligible marsh pursuit after terrain has resolved the player.
fn tick(
    mut zolom: ResMut<Zolom>,
    simulation: Res<WorldSimulation>,
    scene: Res<WorldTerrain>,
    mut runtime: ResMut<WorldRuntime>,
    mut random: ResMut<GameRandom>,
) {
    if !simulation.running() {
        return;
    }
    if let Some(player) = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
    {
        // The swamp-entry side updates every tick, also while pursuit is off. Event 7
        // stores it before the battle so that an escape returns the player to that side.
        let terrain = player.terrain.as_ref().map(|hit| hit.attributes.terrain);
        let current = if zolom.previous_model != player.model {
            zolom.previous_terrain
        } else {
            terrain
        };
        if current == Some(TerrainType::Swamp) && zolom.previous_terrain == Some(TerrainType::Grass)
        {
            runtime.state.zolom_entered_east = player.position.x > ENTRY_SIDE_X;
        }
        zolom.previous_terrain = current;
        zolom.previous_model = player.model;
    }
    if !zolom.enabled {
        return;
    }
    if zolom.reset_pending {
        zolom.trail.clear();
        zolom.next = 0;
        zolom.wander = 0;
        zolom.reset_pending = false;
    }
    let Some(player) = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
    else {
        return;
    };
    if zolom.trail.is_empty() {
        let local = if player.position.z < INITIAL_SIDE_Z {
            Vec2::new(8200.0, 25400.0)
        } else {
            Vec2::new(7500.0, 4600.0)
        };
        let start = Vec3::new(ORIGIN_X + local.x, player.position.y, ORIGIN_Z + local.y);
        zolom.trail = vec![
            ZolomTrailSample {
                position: start,
                heading: 0.0,
            };
            TRAIL_SAMPLES
        ];
        zolom.heading = std::f32::consts::FRAC_PI_2;
    }
    if !PURSUIT_X.contains(&player.position.x) || !PURSUIT_Z.contains(&player.position.z) {
        return;
    }
    let Some(head) = zolom
        .trail
        .get((zolom.next + TRAIL_SAMPLES - 1) % TRAIL_SAMPLES)
        .cloned()
    else {
        return;
    };
    let head = head.position;
    // Contact needs a foot or chocobo model but no particular terrain. It tests the
    // current head before the step: Manhattan distance below 201 world units.
    let rider = player.model.as_ref().is_some_and(|model| {
        model.is_leader()
            || matches!(model, WorldModel::Chocobo | WorldModel::RiddenChocobo)
            || model.carries_rider()
    });
    let distance =
        |point: &Vec3| (player.position.x - point.x).abs() + (player.position.z - point.z).abs();
    if rider && distance(&head) < 201.0 {
        zolom.enabled = false;
        if let Err(error) = runtime.vm.request_system(7) {
            error!("Could not request Zolom event 7: {error:#}");
        }
        return;
    }
    let ahead = |heading: f32| {
        Vec3::new(
            head.x + heading.sin() * 100.0,
            head.y,
            head.z + heading.cos() * 100.0,
        )
    };
    let mut next = ahead(zolom.heading);
    let mut sample_heading = zolom.heading;
    let on_swamp = player
        .terrain
        .as_ref()
        .is_some_and(|hit| TerrainAccess::Zolom.allows(&hit.attributes.terrain));
    if rider && on_swamp {
        // Each turned candidate competes with the straight-ahead sample; the second one
        // wins when both are closer. The turn is 300000 / distance native units, zero
        // within 301 units.
        let straight = distance(&next);
        let turn = if straight < 301.0 {
            0.0
        } else {
            angle::from_native((300000.0 / straight).floor())
        };
        for candidate in [zolom.heading + turn, zolom.heading - turn] {
            let point = ahead(candidate);
            if distance(&point) < straight {
                next = point;
                sample_heading = candidate.rem_euclid(TAU);
            }
        }
        zolom.heading = sample_heading;
    } else {
        let expired = zolom.wander <= 0;
        zolom.wander -= 1;
        if expired {
            zolom.wander = (i16::from(random.rng.random::<u8>()) + 64) >> 2;
            zolom.drift = (i16::from(random.rng.random::<u8>()) - 128) >> 2;
        }
    }
    let floor = scene.sample(&next, head.y);
    if let Some(hit) = floor.filter(|hit| TerrainAccess::Zolom.allows(&hit.attributes.terrain)) {
        next.y = hit.height;
    } else {
        next.x = (63.0 * head.x + ORIGIN_X + 10000.0) / 64.0;
        next.z = (63.0 * head.z + ORIGIN_Z + 15000.0) / 64.0;
        zolom.heading = (zolom.heading + std::f32::consts::PI).rem_euclid(TAU);
        sample_heading = zolom.heading;
    }
    let next_slot = zolom.next;
    if let Some(slot) = zolom.trail.get_mut(next_slot) {
        *slot = ZolomTrailSample {
            position: next,
            heading: sample_heading,
        };
    }
    zolom.next = (zolom.next + 1) % TRAIL_SAMPLES;
    // The drift turns the head every tick in both branches; the sample keeps the heading
    // from before the drift.
    zolom.heading = (zolom.heading + angle::from_native(f32::from(zolom.drift))).rem_euclid(TAU);
}
