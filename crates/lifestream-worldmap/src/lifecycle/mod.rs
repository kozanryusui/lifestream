//! Loads world assets and manages scene entry and exit.
//!
//! Required assets enter the ECS during boot. Handoff requests reach Last and
//! enter initialization. Resource owners install scene state, the VM runs its
//! first pass, then audio and effects initialize before the session owner restores
//! actors. Field exits fade and drain scripts before scene replacement. Resources
//! are replaced on each initialization; visual entities leave on state exit.

pub(crate) mod boot;
mod drain;
mod exit;
pub(crate) mod handoff;
mod request;
mod resources;
pub(crate) use request::accept;
pub(crate) use resources::WorldResources;

use crate::schedule::WorldFixedUpdate;
use crate::{session::WorldSimulation, WorldArrival, WorldFrameSystems, WorldPhase};

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneCamera, WorldScene};

/// Orders resource creation before the first script pass.
///
/// The sets run in order when [`WorldPhase::Load`] begins. Plugins that
/// change game memory for the new world, such as the game moment that the
/// init scripts read, run before [`WorldInitSystems::Create`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldInitSystems {
    /// Resource owners install fresh logical scene state.
    Create,
    /// Applies resource commands before the VM borrows them.
    Flush,
    /// Runs the first system script pass against installed resources.
    Vm,
}

/// Orders camera preparation before render owners consume its first view.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldEnterSystems {
    /// Settles the script-initialized physical camera and queues its view resource.
    Camera,
    /// Applies the camera resource before terrain presentation reads it.
    FlushCamera,
    /// Creates display state from the accepted scene and first camera view.
    Display,
    /// Applies display entities before their cameras activate.
    FlushDisplay,
    /// Starts simulation and requests the scene cameras for the next frame.
    Activate,
}

/// Marks a world display entity for cleanup when the world resets or leaves the scene stack.
#[derive(Bundle)]
pub(crate) struct WorldSceneEntity {
    /// Cleanup marker consumed when [`WorldPhase::Reset`] begins.
    despawn_on_enter: DespawnOnEnter<WorldPhase>,
    /// Cleanup marker consumed when the world leaves the scene stack.
    despawn_on_exit: DespawnOnExit<WorldScene>,
}

impl WorldSceneEntity {
    /// Creates a state-scoped cleanup marker for a world display entity.
    pub fn new() -> Self {
        Self {
            despawn_on_enter: DespawnOnEnter(WorldPhase::Reset),
            despawn_on_exit: DespawnOnExit(WorldScene),
        }
    }
}

/// Registers world scene entry, exit, and activation.
pub(super) struct WorldLifecyclePlugin;

impl Plugin for WorldLifecyclePlugin {
    /// Registers required family loading, acceptance, and state transitions.
    fn build(&self, app: &mut App) {
        boot::configure(app);
        app.configure_sets(
            OnEnter(WorldPhase::Load),
            (
                WorldInitSystems::Create,
                WorldInitSystems::Flush,
                WorldInitSystems::Vm,
            )
                .chain(),
        )
        .add_systems(
            OnEnter(WorldPhase::Load),
            ApplyDeferred.in_set(WorldInitSystems::Flush),
        )
        .configure_sets(
            OnEnter(WorldPhase::Ready),
            (
                WorldEnterSystems::Camera,
                WorldEnterSystems::FlushCamera,
                WorldEnterSystems::Display,
                WorldEnterSystems::FlushDisplay,
                WorldEnterSystems::Activate,
            )
                .chain(),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            ApplyDeferred.in_set(WorldEnterSystems::FlushCamera),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            ApplyDeferred.in_set(WorldEnterSystems::FlushDisplay),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            activate.in_set(WorldEnterSystems::Activate),
        )
        .add_systems(PreUpdate, reveal.run_if(resource_exists::<WorldReveal>))
        .add_systems(
            Last,
            accept
                .in_set(WorldAcceptSystems)
                .run_if(resource_exists::<WorldArrival>),
        )
        .add_systems(OnEnter(WorldPhase::Reset), resume_after_world_cleanup)
        .add_systems(
            WorldFixedUpdate,
            drain::exit
                .in_set(WorldFrameSystems::Vm)
                .run_if(in_state(WorldPhase::Exit)),
        )
        .configure_sets(
            WorldFixedUpdate,
            (
                WorldTransitionSystems::AdvanceFade,
                WorldTransitionSystems::CommitField,
                WorldTransitionSystems::Reinitialize,
                WorldTransitionSystems::BeginField,
            )
                .chain()
                .in_set(WorldFrameSystems::Transition),
        )
        .add_systems(
            WorldFixedUpdate,
            exit::advance.in_set(WorldTransitionSystems::AdvanceFade),
        )
        .add_systems(
            WorldFixedUpdate,
            exit::reinitialize.in_set(WorldTransitionSystems::Reinitialize),
        );
    }
}

/// Starts an accepted replacement after state cleanup removes old visual entities.
fn resume_after_world_cleanup(mut next: ResMut<NextState<WorldPhase>>) {
    next.set(WorldPhase::Load);
}

/// Starts the initialized world after display entities are available.
///
/// The scene cameras stay inactive until [`reveal`] runs on the next frame.
pub(crate) fn activate(mut commands: Commands, mut simulation: ResMut<WorldSimulation>) {
    simulation.active = true;
    commands.insert_resource(WorldReveal);
}

/// Requests the scene cameras for the frame after world activation.
///
/// [`activate`] inserts it; [`reveal`] removes it in the next [`PreUpdate`].
#[derive(Resource)]
pub(crate) struct WorldReveal;

/// Lets the world and sky cameras draw from the frame after activation; runs in [`PreUpdate`].
///
/// The terrain and the opaque fade overlay that scene entry spawns are not
/// drawn on the first rendered frame. Rendering the cameras one frame later
/// keeps that frame from showing the sky above black ground without the fade.
pub(crate) fn reveal(mut commands: Commands, mut cameras: Query<&mut SceneCamera>) {
    commands.remove_resource::<WorldReveal>();
    for mut camera in &mut cameras {
        if camera.scene == Scene::World && !camera.ready {
            camera.ready = true;
        }
    }
}

/// Accepts world arrivals in Last; the application orders it before the scene director.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldAcceptSystems;

/// Orders world exit progress and application field handoff in the transition phase.
///
/// Fade advancement precedes field commit. World replacement is handled next;
/// field preparation runs last after movement and script output settle.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldTransitionSystems {
    /// Advances the exit fade before script drain can begin.
    AdvanceFade,
    /// Captures world state and accepts the prepared field after script drain.
    CommitField,
    /// Captures memory for script-selected world replacement.
    Reinitialize,
    /// Prepares a requested field and freezes the source before fading.
    BeginField,
}

pub use exit::{FieldExitPhase, WorldFieldExit};
pub use handoff::capture as capture_world_handoff;
