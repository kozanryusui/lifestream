//! Reserves ordered phases for authoritative world updates at 30 Hz and the
//! world scene schedules.
//!
//! World systems run in scene schedules that gate systems start while a world
//! scene is on the scene stack:
//!
//! | Schedule | Gate position | Content |
//! | --- | --- | --- |
//! | [`WorldFixedUpdate`] | [`FixedUpdate`], in [`WorldMenuSystems`] | Menu acceptance and the [`WorldFrameSystems`] phases |
//! | [`WorldPresent`] | [`PostUpdate`], before animation and transform propagation | Model, terrain, effect, sky, fade and snow presentation |
//! | [`WorldLight`] | [`PostUpdate`], after transform propagation, before asset events | Model lighting from propagated transforms |
//!
//! Systems inside the schedules keep their own run conditions.

use crate::{menu::WorldMenuSystems, world_scene_active};
use lifestream_app::scene::{run_scene_schedule, WorldScene};

use bevy::{
    app::AnimationSystems, asset::AssetEventSystems, ecs::schedule::ScheduleLabel, prelude::*,
    transform::TransformSystems,
};

/// Runs the world menu acceptance and the [`WorldFrameSystems`] phases each fixed tick.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldFixedUpdate;

/// Runs world presentation before animation and transform propagation.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WorldPresent;

/// Runs world model lighting after transform propagation.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WorldLight;

/// Orders world simulation independently of the field update order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldFrameSystems {
    /// Snapshots world positions and clears transient flags before movement.
    Snapshot,
    /// Updates camera height from the previous resolved position.
    CameraHeight,
    /// Consumes fixed input and resolves tentative movement and entity overlap.
    InputMovement,
    /// Advances scripted camera controls before script execution.
    CameraControl,
    /// Accepts controlled terrain contact before scripts inspect mesh events.
    InputTerrain,
    /// Executes scripts with synchronous access to physical state.
    Vm,
    /// Applies write-only script requests before terrain and late systems advance.
    VmActions,
    /// Resolves scripted movement and bridge sway after scripts.
    Terrain,
    /// Accepts transitions that can suspend subsequent world phases.
    Transition,
    /// Advances submarine travel after terrain and script requests settle.
    SubmarineTransition,
    /// Advances dialog, clearance, boarding, animation, and encounters in order.
    Late,
}

/// Registers the world scene schedules, their gates and the phase ordering.
pub(super) fn configure(app: &mut App) {
    let world_exists = in_state(WorldScene);
    app.init_schedule(WorldFixedUpdate)
        .init_schedule(WorldPresent)
        .init_schedule(WorldLight)
        .add_systems(
            FixedUpdate,
            run_scene_schedule(WorldFixedUpdate)
                .in_set(WorldMenuSystems)
                .run_if(world_exists.clone()),
        )
        .add_systems(
            PostUpdate,
            (
                run_scene_schedule(WorldPresent)
                    .before(AnimationSystems)
                    .before(TransformSystems::Propagate),
                run_scene_schedule(WorldLight)
                    .after(TransformSystems::Propagate)
                    .before(AssetEventSystems),
            )
                .run_if(world_exists),
        )
        .configure_sets(
            WorldFixedUpdate,
            (
                WorldFrameSystems::Snapshot,
                WorldFrameSystems::CameraHeight,
                WorldFrameSystems::InputMovement,
                WorldFrameSystems::CameraControl,
                WorldFrameSystems::InputTerrain,
                WorldFrameSystems::Vm,
                WorldFrameSystems::VmActions,
                WorldFrameSystems::Terrain,
                WorldFrameSystems::Transition,
                WorldFrameSystems::SubmarineTransition,
                WorldFrameSystems::Late,
            )
                .chain()
                .run_if(world_scene_active),
        );
}
