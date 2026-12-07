//! Owns script-directed chocobo route progress and follower movement.
//!
//! The VM requests routes synchronously. Terrain resolution builds a checked
//! triangle path in the late fixed phase; later VM passes observe its real state.
//! A world X/Z region substitutes a fixed route target for the player position.
//! A released wild chocobo runs off along its own searched path ([`release`]);
//! the VM tick removes it when the run ends.

mod release;
mod route;

use crate::model::{presentation::CameraBinding, WorldModel};
use crate::render::TerrainScene;
use crate::schedule::WorldFixedUpdate;
use crate::{
    coordinates, lifecycle::WorldInitSystems, session::WorldSimulation, terrain::WorldTerrain,
    WorldFrameSystems, WorldPhase,
};
use bevy::prelude::*;
use lifestream_vm_world::entity::EntityRef;
use lifestream_vm_world::host::transition::ChocoboRouteChoice;
use release::{DrawnTerrain, ReleaseRun};

/// Describes the script-visible progress of a chocobo route request.
#[derive(Default, PartialEq, Eq)]
pub(crate) enum ChocoboSequenceState {
    /// State 0 has no active route request.
    #[default]
    Idle,
    /// State 1 awaits terrain route construction.
    Searching,
    /// State 2 accepts a follower choice.
    Ready,
    /// State 3 ends the route sequence.
    Terminated,
}

/// Retains a route follower until it reaches the last terrain waypoint.
pub(crate) struct RouteFollower {
    /// Logical actor identity whose physical position moves along the route.
    identity: EntityRef,
    /// Next waypoint in the route, in world units.
    waypoint: usize,
    /// Whether this actor follows the path toward its first waypoint.
    reverse: bool,
    /// Whether the actor reached its endpoint during the latest fixed tick.
    finished: bool,
}

/// Holds script-visible route state and terrain waypoints for the active scene.
/// The VM requests routes; the late fixed terrain phase advances followers.
#[derive(Resource, Default)]
pub(crate) struct ChocoboSequence {
    /// Script-visible route progress retained between fixed ticks.
    pub state: ChocoboSequenceState,
    /// Waypoint positions produced by checked triangle traversal.
    pub route: Vec<Vec3>,
    /// Actors still following the accepted route.
    pub followers: Vec<RouteFollower>,
    /// Route mode selected after terrain path construction.
    pub choice: Option<ChocoboRouteChoice>,
    /// Path search and run of a released wild chocobo.
    pub release: ReleaseRun,
    /// Chocobo whose release run ended; the VM tick releases it before the next script pass.
    pub released: Option<EntityRef>,
}

impl ChocoboSequence {
    /// Selects up to three available actors for an accepted route choice.
    pub fn choose(&mut self, choice: ChocoboRouteChoice, simulation: &WorldSimulation) {
        if self.state != ChocoboSequenceState::Ready {
            return;
        }
        self.choice = Some(choice);
        self.followers.clear();
        let models: &[WorldModel] = if choice == ChocoboRouteChoice::SoloChocobo {
            &[WorldModel::Chocobo]
        } else {
            &[
                WorldModel::Unresolved38,
                WorldModel::ChocoboVariantA,
                WorldModel::ChocoboVariantB,
            ]
        };
        for model in models {
            if let Some((identity, _)) = simulation
                .actors
                .iter()
                .find(|(_, actor)| actor.model.as_ref() == Some(model))
            {
                self.followers.push(RouteFollower {
                    identity: *identity,
                    waypoint: if choice == ChocoboRouteChoice::GroupReverse {
                        self.route.len().saturating_sub(1)
                    } else {
                        0
                    },
                    reverse: choice == ChocoboRouteChoice::GroupReverse,
                    finished: false,
                });
            }
        }
    }
}

/// Builds pending paths and moves active route actors after terrain resolution.
pub(crate) fn tick(
    mut simulation: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    mut sequence: ResMut<ChocoboSequence>,
    scene: Option<Res<TerrainScene>>,
    cameras: Query<(&Camera, &GlobalTransform), With<CameraBinding>>,
) {
    if !simulation.running() {
        return;
    }
    if sequence.state == ChocoboSequenceState::Searching {
        let source = simulation
            .actors
            .values()
            .find(|actor| actor.model.as_ref() == Some(&WorldModel::Chocobo))
            .map(|actor| actor.position);
        let target = simulation
            .controlled
            .as_ref()
            .and_then(|id| simulation.actors.get(id))
            .map(|actor| actor.position);
        if let (Some(source), Some(target)) = (source, target) {
            sequence.route =
                route::find(&terrain, source, route::target(target)).unwrap_or_default();
        }
        sequence.state = if sequence.route.is_empty() {
            ChocoboSequenceState::Terminated
        } else {
            ChocoboSequenceState::Ready
        };
    }
    let sequence = &mut *sequence;
    let route = &sequence.route;
    for follower in &mut sequence.followers {
        let Some(actor) = simulation.actors.get_mut(&follower.identity) else {
            follower.finished = true;
            continue;
        };
        let Some(point) = route.get(follower.waypoint) else {
            continue;
        };
        let delta =
            coordinates::displacement(&actor.position, point, coordinates::NearbyImage::Collision);
        let distance = delta.length();
        if distance <= 120.0 {
            actor.position = *point;
            if follower.reverse {
                if follower.waypoint == 0 {
                    follower.finished = true;
                } else {
                    follower.waypoint -= 1;
                }
            } else {
                follower.waypoint += 1;
                follower.finished = follower.waypoint >= route.len();
            }
        } else {
            let step = delta / distance * 120.0;
            actor.position =
                coordinates::canonical(&(actor.position + Vec3::new(step.x, 0.0, step.y)));
        }
    }
    sequence.followers.retain(|follower| !follower.finished);
    if sequence.choice == Some(ChocoboRouteChoice::SoloChocobo)
        && sequence.followers.is_empty()
        && sequence.state == ChocoboSequenceState::Ready
    {
        sequence.state = ChocoboSequenceState::Terminated;
    }
    // A released wild chocobo's path search starts at the player's triangle.
    let Some(player) = simulation
        .controlled
        .as_ref()
        .and_then(|id| simulation.actors.get(id))
        .cloned()
    else {
        return;
    };
    let drawn = scene.as_deref().and_then(|scene| {
        cameras
            .iter()
            .next()
            .map(|camera| DrawnTerrain { scene, camera })
    });
    let yaw = simulation.camera.current.yaw;
    let release = &mut sequence.release;
    release.requested |= std::mem::take(&mut simulation.release_requested);
    release.begin(
        &player.position,
        player.terrain.as_ref().map(|hit| (hit.mesh, hit.triangle)),
    );
    release.step(&terrain, &player.position, yaw, drawn.as_ref());
    // Chocobo state 3 starts the run once no route follower is active.
    if sequence.state == ChocoboSequenceState::Terminated && sequence.followers.is_empty() {
        if let Some((identity, actor)) = simulation
            .actors
            .iter_mut()
            .find(|(_, actor)| actor.model.as_ref() == Some(&WorldModel::Chocobo))
        {
            if let Some(start) = sequence.release.start(&terrain, identity) {
                actor.position = Vec3::new(start.x, actor.position.y, start.y);
                actor.previous_position = actor.position;
            }
        }
    }
    let Some(runner) = sequence.release.runner().cloned() else {
        return;
    };
    let Some(actor) = simulation.actors.get_mut(&runner) else {
        return;
    };
    let mut heading = actor.target_heading;
    let released = sequence
        .release
        .advance(&terrain, &mut actor.position, &mut heading);
    actor.target_heading = heading;
    actor.movement_heading = heading;
    if released.is_some() {
        sequence.released = released;
        sequence.state = ChocoboSequenceState::Idle;
    }
}

/// Registers chocobo route progress during accepted world frames.
pub(super) struct WorldChocoboPlugin;

impl Plugin for WorldChocoboPlugin {
    /// Registers route progress after terrain and before the next VM wait pass.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            initialize.in_set(WorldInitSystems::Create),
        )
        .add_systems(
            WorldFixedUpdate,
            tick.in_set(WorldFrameSystems::Late)
                .before(crate::session::animate),
        );
    }
}

/// Installs idle route state before the first world script pass.
fn initialize(mut commands: Commands) {
    commands.insert_resource(ChocoboSequence::default());
}
