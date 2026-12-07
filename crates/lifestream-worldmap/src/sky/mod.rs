//! Owns the world sky camera, gradient, and surface artwork.
//!
//! A scene-owned 2D camera draws before terrain. The gradient interpolates its
//! endpoint colors across a quad; three cloud quads cover the repeating strip
//! without sampling beyond the source image.

mod load;
mod material;
mod present;
mod spawn;

pub(crate) use load::load;
pub(crate) use material::SkyMaterial;
pub(crate) use material::SkyMaterialMode;
pub(super) use present::{present, tick};
pub(crate) use spawn::quad;

use crate::schedule::{WorldFixedUpdate, WorldPresent};
use crate::{
    lifecycle::WorldEnterSystems, session::WorldSimulation, vm::WorldRuntime, world_scene_active,
    WorldFrameSystems, WorldPhase,
};
use bevy::prelude::*;
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;

/// Registers world sky geometry and scene presentation.
pub(super) struct WorldSkyPlugin;

impl Plugin for WorldSkyPlugin {
    /// Registers scene entry, cloud timing, and sky presentation systems.
    fn build(&self, app: &mut App) {
        app.add_plugins(material::SkyMaterialPlugin)
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                load_assets.in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(
                OnEnter(WorldPhase::Ready),
                spawn_scene.in_set(WorldEnterSystems::Display),
            )
            .add_systems(
                WorldFixedUpdate,
                tick.in_set(WorldFrameSystems::Late)
                    .run_if(crate::simulation_running),
            )
            .add_systems(WorldPresent, present.run_if(world_scene_active));
    }
}

/// Loads sky artwork and geometry during required-resource boot.
fn load_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut commands: Commands,
) -> Result<()> {
    commands.insert_resource(load(&vfs.vfs, &mut images, &mut meshes, &mut materials)?);
    Ok(())
}

/// Creates sky entities for the accepted world family.
fn spawn_scene(
    mut commands: Commands,
    artwork: Res<SkyArtwork>,
    runtime: Res<WorldRuntime>,
    simulation: Res<WorldSimulation>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    commands.insert_resource(SkyState {
        last_yaw: simulation.camera.current.yaw,
        cloud_u: 0,
    });
    spawn::spawn(
        &mut commands,
        &mut meshes,
        &mut materials,
        &runtime.state.configuration.selection.family,
        &artwork,
    );
}

/// Retains boot-registered sky geometry and material handles.
#[derive(Clone, Resource)]
pub(crate) struct SkyArtwork {
    /// White image sampled by scene gradient materials.
    pub white: Handle<Image>,
    /// Cloud quad geometry in logical sky pixels.
    pub cloud_mesh: Handle<Mesh>,
    /// Meteor quad geometry in logical sky pixels.
    pub meteor_mesh: Handle<Mesh>,
    /// Cloud strip material.
    pub cloud_material: Handle<SkyMaterial>,
    /// Meteor artwork material.
    pub meteor_material: Handle<SkyMaterial>,
}

/// Marks a scene-owned sky camera for activation with the world camera.
#[derive(Component)]
pub(crate) struct SkyCameraBinding;

/// Stores fixed cloud phase for the accepted surface scene.
#[derive(Resource)]
pub(super) struct SkyState {
    /// Last consumed camera yaw in radians.
    pub last_yaw: f32,
    /// U offset in source texels, wrapped to 0..255.
    pub cloud_u: i32,
}

/// Connects the gradient quad to the scene's evaluated sky colors.
#[derive(Component)]
pub(super) struct SkyGradient;

/// Identifies a repeated cloud quad within the 320-pixel logical viewport.
#[derive(Component)]
pub(super) struct SkyCloudTile {
    /// Tile number in the left-to-right group, from zero through two.
    pub tile: u8,
}

/// Identifies the script-controlled Meteor quad.
#[derive(Component)]
pub(super) struct SkyMeteor;
