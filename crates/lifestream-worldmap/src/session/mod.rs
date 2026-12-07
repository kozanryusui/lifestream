//! Owns scene actors and advances their ordered fixed simulation.
//!
//! Physical records are keyed by logical identity. Render entities never own
//! positions. Explicit scene activation gates input and all fixed phases.

mod input;
mod step;
mod terrain;

use crate::schedule::WorldFixedUpdate;
use crate::{
    camera::{self, WorldCamera, WorldCameraMode},
    encounter,
    lifecycle::WorldInitSystems,
    model::{HighwindAppearance, ModelCatalog, WorldModel},
    terrain::WorldTerrain,
    vehicles::{self, FlightState, RiderState},
    vm::WorldRuntime,
    WorldFrameSystems, WorldMenuPhase, WorldPhase, WorldPhysicalEntity,
};

use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneDirectorSystems, SceneStack};
use lifestream_vm_world::entity::EntityRef;
use log::{error, info};
use std::collections::BTreeMap;

/// Retains authoritative actors while world gameplay owns the scene.
#[derive(Resource)]
pub struct WorldSimulation {
    /// Physical records keyed by stable logical actor identity.
    pub actors: BTreeMap<EntityRef, WorldPhysicalEntity>,
    /// Glacier guide poles outside script actor traversal, indexed by placement slot.
    pub glacier_markers: [Option<WorldPhysicalEntity>; 3],
    /// Controlled identity, which must remain present while the scene is active.
    pub controlled: Option<EntityRef>,
    /// Actors retained by the controlled vehicle or an in-progress script attachment.
    pub(crate) riders: RiderState,
    /// Controlled aircraft transition and motion state for this scene.
    pub(crate) flight: Option<FlightState>,
    /// Accepted aircraft exit awaiting logical player and event notification.
    pub completed_vehicle_dismount: Option<(WorldModel, EntityRef)>,
    /// Accepted rider placement restored by the world return-position command, in world units.
    pub remembered_return_position: Option<Vec3>,
    /// Set when a wild chocobo (model 4) is dismounted; the chocobo owner starts its release path search.
    pub(crate) release_requested: bool,
    /// Ground-camera targets and snapshots owned by this scene.
    pub(crate) camera: WorldCamera,
    /// Activation latch; false prevents input consumption and physical advancement.
    ///
    /// [`crate::lifecycle`] sets it once when gameplay starts. Every write of
    /// `false` is final for this simulation; the next world load creates a new
    /// one.
    pub active: bool,
    /// Suspension latch; true while the world is on the scene stack below a
    /// battle or a menu. [`follow_scene_stack`] writes it in [`Last`] after the
    /// scene director, so it changes in the frame of the push or the pop.
    pub suspended: bool,
    /// Step of the party-menu round trip; the menu module owns it. Every
    /// step other than [`WorldMenuPhase::Closed`] pauses the simulation and the
    /// active texture time.
    pub menu: WorldMenuPhase,
    /// Previous controlled displacement flag consumed by height following.
    moved: bool,
    /// Controlled actor placement accepted before scripts in the current fixed tick.
    input_resolution: Option<InputResolution>,
    /// Remaining 30 Hz moving updates of forest height limiting for the controlled actor.
    forest_hold: u8,
    /// Signed height step in world Y units of the active forest limiter; zero when idle.
    forest_step: i32,
    /// Moving Buggy clip, 1 through 4, shared by every Buggy; zero before the first move.
    ///
    /// Clip 1 drives, 2 deploys the propellers, 3 crosses water and 4 retracts
    /// the propellers, like the original's state `00e3a858`.
    buggy_clip: usize,
}

/// Records the controlled actor's pre-script terrain acceptance for the current fixed tick.
struct InputResolution {
    /// Logical identity that received player input.
    identity: EntityRef,
    /// Actor position in world units at the start of this fixed tick.
    previous: Vec3,
    /// Accepted actor position in world units before script execution.
    accepted: Vec3,
}

impl WorldSimulation {
    /// Returns whether the world advances: active, without a party-menu round
    /// trip and not suspended.
    pub fn running(&self) -> bool {
        self.active && self.menu == WorldMenuPhase::Closed && !self.suspended
    }

    /// Stops the simulation after an error and requests [`WorldPhase::Failed`].
    pub(crate) fn fail(&mut self, next: &mut NextState<WorldPhase>) {
        self.active = false;
        next.set(WorldPhase::Failed);
    }

    /// Creates an inactive population for script initialization without a player model.
    pub(crate) fn uninitialized() -> Self {
        Self {
            actors: BTreeMap::new(),
            glacier_markers: std::array::from_fn(|_| None),
            controlled: None,
            riders: RiderState::Unattached,
            flight: None,
            completed_vehicle_dismount: None,
            remembered_return_position: None,
            release_requested: false,
            camera: WorldCamera::new(0.0, WorldCameraMode::Distant),
            active: false,
            suspended: false,
            menu: WorldMenuPhase::Closed,
            moved: false,
            input_resolution: None,
            forest_hold: 0,
            forest_step: 0,
            buggy_clip: 0,
        }
    }
}

/// Registers physical world simulation phases.
pub(super) struct WorldSessionPlugin;

impl Plugin for WorldSessionPlugin {
    /// Registers scene setup and ordered fixed simulation.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            create_simulation.in_set(WorldInitSystems::Create),
        )
        .add_systems(OnEnter(WorldPhase::InitEffects), initialize_simulation)
        .add_systems(Last, follow_scene_stack.after(SceneDirectorSystems))
        .add_systems(
            WorldFixedUpdate,
            snapshot.in_set(WorldFrameSystems::Snapshot),
        )
        .add_systems(
            WorldFixedUpdate,
            follow_height.in_set(WorldFrameSystems::CameraHeight),
        )
        .add_systems(
            WorldFixedUpdate,
            input::input.in_set(WorldFrameSystems::InputMovement),
        )
        .add_systems(
            WorldFixedUpdate,
            camera.in_set(WorldFrameSystems::CameraControl),
        )
        .add_systems(
            WorldFixedUpdate,
            terrain::input_terrain.in_set(WorldFrameSystems::InputTerrain),
        )
        .add_systems(
            WorldFixedUpdate,
            terrain::terrain.in_set(WorldFrameSystems::Terrain),
        )
        .add_systems(WorldFixedUpdate, animate.in_set(WorldFrameSystems::Late));
    }
}

/// Restores a fresh simulation and camera before the first script pass.
/// A failed restore removes the previous scene's simulation before VM setup.
fn create_simulation(
    mut commands: Commands,
    runtime: Res<WorldRuntime>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let mut simulation = WorldSimulation::uninitialized();
    if let Err(error) = camera::restore(
        &mut simulation.camera,
        &runtime.state.configuration.arrival,
        &runtime.state.saved,
    ) {
        error!("world camera initialization failed: {error:#}");
        // Scene resources persist across loads; the VM must not use the previous camera.
        commands.remove_resource::<WorldSimulation>();
        next.set(WorldPhase::Failed);
        return;
    }
    commands.insert_resource(simulation);
}

/// Restores vehicle control and settles actor placement after effect initialization.
/// A failed restore enters [`WorldPhase::Failed`].
fn initialize_simulation(
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    encounter::publish_underwater(&mut memory, &catalog);
    if let Err(error) = vehicles::restore_control(&mut runtime, &mut simulation, &terrain) {
        error!("world scene control restoration failed: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    info!("World scene running");
    next.set(WorldPhase::Ready);
}

/// Snapshots accepted poses before movement, preserving preceding terrain feedback.
fn snapshot(mut simulation: ResMut<WorldSimulation>) {
    if simulation.running() {
        simulation.snapshot();
    }
}

/// Follows the preceding accepted actor height before consuming input.
fn follow_height(mut scene: ResMut<WorldSimulation>) {
    if scene.running() {
        scene.follow_height();
    }
}

/// Advances camera targets before scripts can observe the fixed sample.
fn camera(mut scene: ResMut<WorldSimulation>, terrain: Res<WorldTerrain>) {
    if scene.running() {
        scene.update_camera(&terrain);
    }
}

/// Advances facing and clip phases after terrain has accepted physical movement.
pub fn animate(
    models: Res<ModelCatalog>,
    mut scene: ResMut<WorldSimulation>,
    choice: Res<HighwindAppearance>,
) {
    if !scene.running() {
        return;
    }
    scene.animate(&models, &choice.highwind);
}

/// Sets [`WorldSimulation::suspended`] from the scene stack when the stack changes.
fn follow_scene_stack(stack: Res<State<SceneStack>>, simulation: Option<ResMut<WorldSimulation>>) {
    let Some(mut simulation) = simulation else {
        return;
    };
    let suspended = stack.suspended.contains(&Scene::World);
    if simulation.suspended != suspended {
        simulation.suspended = suspended;
    }
}
