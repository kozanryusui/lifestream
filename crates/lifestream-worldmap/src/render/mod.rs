//! Presents terrain meshes through bounded, wrapped Bevy neighborhoods.
//!
//! [`TerrainScene`] owns material handles and presentation inputs.
//! [`crate::terrain::WorldTerrain`] owns geometry, while placement
//! entities own display meshes.

mod blend;
mod material;
mod mesh;
mod neighborhood;
mod projection;
mod refresh;
mod view;

pub(crate) use blend::WorldBlend;
pub(crate) use material::WorldTerrainMaterialPlugin;
pub(crate) use material::{WorldTerrainMaterial, WorldTerrainUniform};
pub(crate) use projection::WorldProjection;
pub(crate) use view::WorldRenderView;

use crate::schedule::WorldPresent;
use crate::{
    camera::WorldCameraSetup,
    lifecycle::{WorldEnterSystems, WorldResources},
    textures::TerrainTextures,
    vm::WorldRuntime,
    world_scene_active, WorldMapKind, WorldPhase,
};
pub(crate) use neighborhood::present;
use neighborhood::Placement;

use bevy::prelude::*;

/// Marks terrain placement roots created by neighborhood presentation.
/// The next presentation pass updates their transforms until scene exit despawns them.
#[derive(Component)]
pub(crate) struct TerrainPlacementRoot;

/// Perspective focal length in logical viewport pixels.
pub(crate) const WORLD_FOCAL_LENGTH: f32 = 400.0;
/// Focal-length reduction in logical pixels at flight blend 0x100.
pub(crate) const WORLD_FLIGHT_FOCAL_REDUCTION: f32 = 200.0;
/// Curvature scale of a 4:3 view in quarter-horizontal-distance units.
///
/// The original divides the depth past the cutoff by `64`. The radial drop
/// with the extended drawing range lowers the horizon at the screen sides
/// below the sky's lower edge with `64`, so a 4:3 view uses `90`.
const WORLD_CURVATURE_SCALE: f32 = 90.0;

/// Returns the curvature scale in quarter-horizontal-distance units for a logical view `size`.
///
/// The drop is `(d / scale)^2`. Views up to 4:3 use [`WORLD_CURVATURE_SCALE`].
/// A wider view scales it by its aspect over 4:3, so the horizon at the screen
/// sides, which reach farther from the focus, stays above the lower edge of
/// the sky. A 1280x540 window gets 160.
pub(crate) fn curvature_scale(size: Vec2) -> f32 {
    let aspect = size.x / size.y;
    if aspect.is_finite() {
        WORLD_CURVATURE_SCALE * (aspect * 3.0 / 4.0).max(1.0)
    } else {
        WORLD_CURVATURE_SCALE
    }
}

/// Surface curvature cutoff in quarter-horizontal-distance units.
pub(crate) const WORLD_CURVATURE_CUTOFF: f32 = 5000.0;
/// Curvature cutoff reduction in quarter-horizontal-distance units at flight blend 0x100.
pub(crate) const WORLD_FLIGHT_CURVATURE_REDUCTION: f32 = 2500.0;
/// Terrain coverage radius in world units.
pub(crate) const WORLD_VIEW_DISTANCE: f32 = 131072.0;

/// Owns terrain display state from accepted scene entry until world exit.
/// Post-update presentation reads the current terrain and updates placement meshes.
#[derive(Resource)]
pub(crate) struct TerrainScene {
    /// Scene-owned texture clock and GPU material bindings.
    pub textures: TerrainTextures,
    /// Presentation snapshot supplied before terrain presentation in each frame.
    pub view: WorldRenderView,
    /// Radial terrain coverage from the camera in world units.
    pub view_distance: f32,
    /// Whether conversion applies the native texel inset; chosen at activation.
    inset: bool,
    /// Visible placements with their currently resolved source geometry.
    placements: Vec<Placement>,
    /// Last focus used to position wrapped display roots in world relative units.
    previous_focus: Option<Vec3>,
    /// Last curvature cutoff used to bound terrain batches in quarter-distance units.
    previous_cutoff: Option<f32>,
    /// Last source-geometry revision uploaded to display meshes.
    previous_revision: Option<u64>,
}

impl TerrainScene {
    /// Reports whether the terrain neighborhood draws the canonical mesh at `coordinate`.
    pub(crate) fn draws(&self, coordinate: IVec2) -> bool {
        self.placements
            .iter()
            .any(|placement| placement.coordinate == coordinate)
    }

    /// Starts an empty display neighborhood from terrain materials.
    pub fn new(textures: TerrainTextures, view: WorldRenderView, inset: bool) -> Self {
        Self {
            textures,
            view,
            view_distance: WORLD_VIEW_DISTANCE,
            inset,
            placements: Vec::new(),
            previous_focus: None,
            previous_cutoff: None,
            previous_revision: None,
        }
    }
}

/// Registers terrain display materials and scene presentation.
pub(super) struct WorldRenderPlugin;

impl Plugin for WorldRenderPlugin {
    /// Registers terrain material, entry, and presentation systems.
    fn build(&self, app: &mut App) {
        app.add_plugins(WorldTerrainMaterialPlugin)
            .add_systems(
                OnEnter(WorldPhase::Ready),
                initialize.in_set(WorldEnterSystems::Display),
            )
            .add_systems(
                WorldPresent,
                present
                    .after(crate::model::presentation::present)
                    .run_if(world_scene_active),
            );
    }
}

/// Registers terrain materials and the first display view for an accepted scene.
fn initialize(
    mut commands: Commands,
    resources: Res<WorldResources>,
    runtime: Res<WorldRuntime>,
    camera: Res<WorldCameraSetup>,
    mut materials: ResMut<Assets<WorldTerrainMaterial>>,
) {
    let family = match &runtime.state.configuration.selection.family {
        WorldMapKind::Surface => &resources.surface,
        WorldMapKind::Underwater => &resources.underwater,
        WorldMapKind::Glacier => &resources.glacier,
    };
    let textures = TerrainTextures::register(&family.textures, &mut materials);
    commands.insert_resource(TerrainScene::new(textures, camera.view.clone(), true));
}
