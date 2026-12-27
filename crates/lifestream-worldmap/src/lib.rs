//! Loads world maps and runs world scripts, movement and presentation.
//!
//! World owns map-family resources, scene entities and the world VM. Application
//! adapters coordinate field handoffs. Simulation runs at 30 Hz while model,
//! camera, terrain and UI presentation interpolate fixed samples.
//!
//! The plugin loads and registers world assets before interactive scenes and reserves
//! fixed-frame phases. Accepted scenes own scripts, physical actors,
//! cameras, terrain, and presentation through field handoffs.

mod angle;
mod audio;
mod camera;
mod catalog;
mod catch;
mod chocobo;
mod coordinates;
mod dialog;
mod effects;
mod encounter;
mod entity;
mod entrance;
mod environment;
mod fade;
mod frame;
mod glacier;
mod input;
mod lifecycle;
mod menu;
pub use menu::{WorldMenuPhase, WorldMenuRequest, WorldMenuSystems};

mod model;
/// Logical world actor identity used at module boundaries.
pub use model::WorldModel;
mod movement;
mod navigation;
mod persistence;
mod render;
mod schedule;
mod session;
mod sky;
mod state;
mod terrain;
mod textures;
mod vehicles;
mod vm;
mod zolom;

pub use audio::WorldAudio;
pub use audio::WorldEarlyMainTheme;
pub use catch::WorldChocoboCatch;
pub use dialog::WorldDialog;
pub use encounter::{
    WorldBattleFinished, WorldBattleSource, WorldEncounterGate, WorldYuffieEncounters,
};
use entity::WorldPhysicalEntity;
pub use entrance::{
    Remount, RiderEntrance, WorldCraterBarrier, WorldDestinationOverrides, WorldEntranceLocks,
    WorldEntranceRiders, WorldZoneEntrances, ZoneEntrance,
};
pub use fade::WorldFade;
pub use lifecycle::WorldEnterSystems;
pub(crate) use lifecycle::WorldSceneEntity;
pub use navigation::NavigationMode;
pub use persistence::capture as capture_world;
pub use schedule::{WorldFixedUpdate, WorldFrameSystems};
pub use session::WorldSimulation;
pub use state::world_scene_active;
pub use state::{WorldArrival, WorldConfiguration, WorldLeader, WorldMapKind, WorldPhase};
pub use terrain::is_bridge;
pub use terrain::{WorldBaseTerrainBlocks, WorldTerrain};
pub use vm::systems::simulation_running;
pub use vm::WorldRuntime;
pub use vm::WorldWithheldModels;

use bevy::prelude::*;
use lifestream_app::game::entrance::{WorldEntranceChecked, WorldEntranceShuffle};
use lifestream_app::scene::{Scene, SceneFailed};
use lifestream_render::model::ModelMaterialPlugin;

/// Registers boot assets, inactive lifecycle, and world frame phases.
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    /// Registers world schedules and required-resource loading.
    fn build(&self, app: &mut App) {
        ui::configure(app);
        menu::register(app);
        encounter::register(app);
        app.init_resource::<WorldEntranceLocks>();
        app.init_resource::<WorldEarlyMainTheme>();
        app.init_resource::<WorldDestinationOverrides>();
        app.init_resource::<WorldEntranceShuffle>();
        app.add_message::<WorldEntranceChecked>();
        app.init_resource::<WorldEntranceRiders>();
        app.init_resource::<WorldZoneEntrances>();
        app.init_resource::<WorldCraterBarrier>();
        app.init_resource::<WorldChocoboCatch>();
        app.init_resource::<WorldWithheldModels>();
        if !app.is_plugin_added::<ModelMaterialPlugin>() {
            app.add_plugins(ModelMaterialPlugin);
        }
        app.add_sub_state::<WorldPhase>()
            .add_systems(OnEnter(WorldPhase::Failed), report_failure);
        schedule::configure(app);
        app.add_plugins((
            audio::WorldAudioPlugin,
            camera::WorldCameraPlugin,
            chocobo::WorldChocoboPlugin,
            dialog::WorldDialogPlugin,
            effects::WorldEffectsPlugin,
            environment::WorldEnvironmentPlugin,
            fade::WorldFadePlugin,
            glacier::WorldGlacierPlugin,
            lifecycle::WorldLifecyclePlugin,
            model::WorldModelPlugin,
        ))
        .add_plugins((
            frame::WorldFramePlugin,
            navigation::WorldNavigationPlugin,
            render::WorldRenderPlugin,
            session::WorldSessionPlugin,
            sky::WorldSkyPlugin,
            terrain::WorldTerrainPlugin,
            vehicles::WorldVehiclesPlugin,
            vm::WorldVmPlugin,
            zolom::ZolomPlugin,
        ));
    }
}

pub mod ui;

pub use lifecycle::{
    capture_world_handoff, FieldExitPhase, WorldAcceptSystems, WorldFieldExit, WorldInitSystems,
    WorldTransitionSystems,
};
pub use vm::PendingTransition;

/// Reports a failed world scene to the scene director when [`WorldPhase::Failed`] starts.
fn report_failure(mut failed: MessageWriter<SceneFailed>) {
    failed.write(SceneFailed(Scene::World));
}
