//! Registers Zolom assets, pursuit state, and trail presentation.
//!
//! The plugin loads trail artwork during boot and creates state and display
//! entities on world entry. Fixed updates apply script requests before pursuit.

use super::{load, presentation, tick, Zolom};
use crate::schedule::{WorldFixedUpdate, WorldPresent};
use crate::{
    lifecycle::WorldEnterSystems, vm::WorldRuntime, world_scene_active, WorldFrameSystems,
    WorldPhase,
};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;
use lifestream_render::model::UnlitMaterial;

use bevy::prelude::*;

/// Registers Zolom pursuit, trail creation, and presentation.
pub(crate) struct ZolomPlugin;

impl Plugin for ZolomPlugin {
    /// Registers Zolom systems for each accepted world scene.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::LoadRequiredResources),
            load_assets.in_set(AppLoadSystems::RequiredResources),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            (initialize, presentation::spawn).in_set(WorldEnterSystems::Display),
        )
        .add_systems(
            WorldFixedUpdate,
            apply_requests.in_set(WorldFrameSystems::VmActions),
        )
        .add_systems(
            WorldFixedUpdate,
            tick.in_set(WorldFrameSystems::Late)
                .after(crate::chocobo::tick)
                .run_if(in_state(WorldPhase::Ready)),
        )
        .add_systems(
            WorldPresent,
            presentation::present
                .after(crate::render::present)
                .run_if(world_scene_active),
        );
    }
}

/// Creates pursuit state after an accepted scene has installed its VM output.
fn initialize(mut commands: Commands, mut runtime: ResMut<WorldRuntime>) {
    let mut zolom = Zolom::default();
    drain_requests(&mut runtime, &mut zolom);
    commands.insert_resource(zolom);
}

/// Applies script pursuit requests before the late Zolom update.
fn apply_requests(mut runtime: ResMut<WorldRuntime>, mut zolom: ResMut<Zolom>) {
    drain_requests(&mut runtime, &mut zolom);
}

/// Consumes the pending pursuit request.
fn drain_requests(runtime: &mut WorldRuntime, zolom: &mut Zolom) {
    if std::mem::take(&mut runtime.commands.enable_zolom) {
        if !zolom.enabled {
            zolom.reset_pending = true;
        }
        zolom.enabled = true;
    }
}

/// Loads Zolom trail artwork during required-resource boot.
fn load_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<UnlitMaterial>>,
    mut commands: Commands,
) -> Result<()> {
    commands.insert_resource(load(&vfs.vfs, &mut images, &mut materials)?);
    Ok(())
}
