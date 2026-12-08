//! Owns Great Glacier storm timing and guide pole placement.
//!
//! The scene resource advances from accepted fixed player input. Pole poses live
//! with physical scene actors. Glacier updates their saved positions when they
//! change, and general handoff copies those fields from the world snapshot.

mod snow;

pub(crate) use snow::GlacierSnow;

use crate::{
    coordinates, input::WorldIntent, session::WorldSimulation, terrain::WorldTerrain,
    vm::WorldRuntime, WorldArrival, WorldMapKind, WorldModel, WorldPhase, WorldPhysicalEntity,
};
use bevy::prelude::*;
use lifestream_state::{WorldMarkerPosition, WorldSnapshot};
use log::error;
use rand::{rngs::SmallRng, RngExt};
use std::f32::consts::TAU;

/// Native pole distance in world X/Z units.
const POLE_DISTANCE: f32 = 300.0;
/// Native storm yaw step of 16 units in radians.
const STORM_YAW_STEP: f32 = TAU / 256.0;

/// Registers Glacier snow assets and scene state after the first world script pass.
pub(super) struct WorldGlacierPlugin;

impl Plugin for WorldGlacierPlugin {
    /// Registers snow loading and fresh Glacier timing for each accepted scene.
    fn build(&self, app: &mut App) {
        app.add_plugins(snow::GlacierSnowPlugin);
        app.add_systems(OnEnter(WorldPhase::InitVm), initialize);
    }
}

/// Retains fixed storm timing and the next guide pole identity for a Glacier scene.
#[derive(Resource)]
pub(crate) struct GlacierScene {
    /// Eligible fixed ticks remaining before the next storm cycle.
    countdown: i32,
    /// Countdown boundary where both snow channels start.
    threshold: i32,
    /// Display heading plus smoothed camera yaw at the threshold, in radians.
    heading_latch: f32,
    /// Signed camera target change while the storm rotates, in radians per tick.
    yaw_step: f32,
    /// Next pole slot in 0..3; the persistent byte is normalized at entry.
    next_slot: usize,
}

/// Installs Glacier timing after the first script pass and restores poles for context one.
fn initialize(
    mut commands: Commands,
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
) {
    if runtime.state.configuration.selection.family == WorldMapKind::Glacier {
        if matches!(
            runtime.state.configuration.arrival,
            WorldArrival::Return { .. }
        ) {
            for (slot, marker) in runtime.state.saved.markers.iter().enumerate() {
                if let Some(marker) = marker {
                    simulation.glacier_markers[slot] = GlacierScene::place_pole(
                        &terrain,
                        slot,
                        Vec3::new(f32::from(marker.x), 0.0, f32::from(marker.z)),
                        0.0,
                    );
                }
            }
        } else {
            runtime.state.saved.markers.fill(None);
        }
        runtime.state.saved.next_marker %= 3;
        commands.insert_resource(GlacierScene {
            countdown: 0,
            threshold: 0,
            heading_latch: 0.0,
            yaw_step: 0.0,
            next_slot: usize::from(runtime.state.saved.next_marker),
        });
    } else {
        commands.remove_resource::<GlacierScene>();
    }
}

impl GlacierScene {
    /// Advances a storm from held directions and places a pole on an action edge.
    /// The returned heading compensates the controlled model after input movement.
    /// Marker changes update the saved snapshot in the same fixed tick.
    pub fn advance(
        &mut self,
        simulation: &mut WorldSimulation,
        terrain: &WorldTerrain,
        snow: &mut GlacierSnow,
        rng: &mut SmallRng,
        saved: &mut WorldSnapshot,
        intent: &WorldIntent,
        marker_pressed: bool,
    ) -> Option<f32> {
        let camera_yaw = simulation.camera.current.yaw;
        if self.countdown == self.threshold {
            let heading = simulation
                .controlled
                .as_ref()
                .and_then(|id| simulation.actors.get(id))
                .map_or(0.0, |actor| actor.heading);
            self.heading_latch = (heading + camera_yaw).rem_euclid(TAU);
            snow.trigger();
        }
        let compensated = (self.countdown < self.threshold)
            .then(|| (self.heading_latch - camera_yaw).rem_euclid(TAU));
        if intent.direction != IVec2::ZERO
            || intent.stick.is_some()
            || self.countdown < self.threshold
        {
            self.countdown -= 1;
        }
        if self.countdown <= 0 {
            let duration = rng.random::<u8>();
            let threshold = rng.random::<u8>();
            let direction = rng.random::<u8>();
            self.countdown = i32::from(duration) + 128;
            self.threshold = i32::from(threshold >> 3) + 64;
            self.yaw_step = if direction & 2 == 0 {
                -STORM_YAW_STEP
            } else {
                STORM_YAW_STEP
            };
        }
        if marker_pressed && self.countdown >= self.threshold {
            self.place_marker(simulation, terrain, saved);
        }
        if self.countdown < self.threshold {
            simulation.camera.target_yaw =
                (simulation.camera.target_yaw + self.yaw_step).rem_euclid(TAU);
        }
        compensated
    }

    /// Places the selected pole ahead of the camera and saves its cyclic slot and position.
    fn place_marker(
        &mut self,
        simulation: &mut WorldSimulation,
        terrain: &WorldTerrain,
        saved: &mut WorldSnapshot,
    ) {
        let slot = self.next_slot;
        self.next_slot = (self.next_slot + 1) % 3;
        saved.next_marker = self.next_slot as u8;
        let Some(player) = simulation
            .controlled
            .as_ref()
            .and_then(|id| simulation.actors.get(id))
        else {
            return;
        };
        // The pole lands in the same screen direction from the player at every
        // camera yaw, as ground movement does. A negative rotation about the Y
        // axis is a positive X/Z planar rotation.
        let forward =
            Mat2::from_angle(simulation.camera.current.yaw) * Vec2::new(0.0, POLE_DISTANCE);
        let candidate = coordinates::canonical(&Vec3::new(
            player.position.x + forward.x,
            player.position.y,
            player.position.z + forward.y,
        ));
        let Some(actor) = Self::place_pole(terrain, slot, candidate, player.position.y) else {
            return;
        };
        let (Ok(x), Ok(z)) = (
            u16::try_from(actor.position.x.round() as i32),
            u16::try_from(actor.position.z.round() as i32),
        ) else {
            error!("Glacier guide pole is outside saved world coordinates at {candidate:?}");
            return;
        };
        simulation.glacier_markers[slot] = Some(actor);
        saved.markers[slot] = Some(WorldMarkerPosition { x, z });
    }

    /// Returns a pole at sampled terrain height or absence when terrain has no surface.
    fn place_pole(
        terrain: &WorldTerrain,
        slot: usize,
        candidate: Vec3,
        previous_height: f32,
    ) -> Option<WorldPhysicalEntity> {
        let Some(hit) = terrain.sample(&candidate, previous_height) else {
            error!("Glacier guide pole has no terrain at {candidate:?}");
            return None;
        };
        let model = match slot {
            0 => WorldModel::SnowPoleA,
            1 => WorldModel::SnowPoleB,
            _ => WorldModel::SnowPoleC,
        };
        let position = Vec3::new(candidate.x, hit.height, candidate.z);
        Some(WorldPhysicalEntity {
            position,
            previous_position: position,
            terrain: Some(hit),
            model: Some(model),
            ..Default::default()
        })
    }
}
