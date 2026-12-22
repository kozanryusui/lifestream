//! Owns world model assets and per-instance skeletal presentation.
//!
//! Boot registers immutable assets. Scenes select the Highwind appearance;
//! actors own their bone entities, material instances, and playback phase.

pub(super) mod animation;
mod leader;
mod load;
pub(crate) mod presentation;
pub(super) mod reconcile;
mod source;
mod spawn;

pub(crate) use load::load;

/// Logical world actor identity used by scene and catalog state.
pub use lifestream_vm_world::model::WorldModel;

use crate::schedule::{WorldLight, WorldPresent};
use crate::{lifecycle::WorldEnterSystems, vm::WorldRuntime, world_scene_active, WorldPhase};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;
use lifestream_render::model::{skeleton::Skeleton, ModelMaterial};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::HighwindModel;
use std::{collections::BTreeMap, sync::Arc};

/// Registers world model boot assets and scene instance presentation.
pub(super) struct WorldModelPlugin;

impl Plugin for WorldModelPlugin {
    /// Registers model loading and actor display systems.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::LoadRequiredResources),
            load_assets.in_set(AppLoadSystems::RequiredResources),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            select_appearance.in_set(WorldEnterSystems::Display),
        )
        .add_systems(
            WorldPresent,
            (
                leader::follow,
                reconcile::reconcile,
                reconcile::recolor,
                presentation::present,
            )
                .chain()
                .run_if(world_scene_active),
        )
        .add_systems(WorldLight, reconcile::light.run_if(world_scene_active));
    }
}

/// Selects the accepted scene's Highwind model before actor presentation starts.
///
/// [`leader::follow`] sets the figure of the leader before the first actor spawns.
fn select_appearance(mut commands: Commands, runtime: Res<WorldRuntime>) {
    commands.insert_resource(WorldAppearance {
        highwind: runtime.state.configuration.selection.highwind,
        leader: None,
    });
}

/// Loads the world model catalog during required-resource boot.
fn load_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut clips: ResMut<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut commands: Commands,
) -> Result<()> {
    commands.insert_resource(load(
        &vfs.vfs,
        &mut images,
        &mut meshes,
        &mut materials,
        &mut clips,
        &mut graphs,
    )?);
    Ok(())
}

/// Retains boot-registered render assets for world actor instances.
#[derive(Resource)]
pub(crate) struct ModelCatalog {
    /// Definitions keyed by model identity; instances borrow their handles.
    pub(crate) definitions: BTreeMap<WorldModel, Arc<ModelAssets>>,
    /// Figures of leaders without a world model, loaded when they first lead.
    pub(crate) leaders: Vec<(CharacterId, Arc<ModelAssets>)>,
}

impl ModelCatalog {
    /// Selects a model's registered assets for the appearance of the scene.
    pub fn select(
        &self,
        model: &WorldModel,
        appearance: &WorldAppearance,
    ) -> Option<&Arc<ModelAssets>> {
        let leader = appearance
            .leader
            .filter(|_| model == &WorldModel::Cloud)
            .and_then(|leader| self.leaders.iter().find(|(id, _)| *id == leader));
        if let Some((_, assets)) = leader {
            Some(assets)
        } else if model == &WorldModel::Highwind && appearance.highwind == HighwindModel::Alternate
        {
            self.definitions.get(&WorldModel::AlternateHighwind)
        } else {
            self.definitions.get(model)
        }
    }
}

/// Selects the appearance of a world scene's model instances.
///
/// The model plugin replaces it on each scene entry. Model systems read it while the world runs.
#[derive(Resource)]
pub(crate) struct WorldAppearance {
    /// Appearance selected from story or autosave context at scene entry.
    pub highwind: HighwindModel,
    /// Leader whose figure the Cloud actor shows; [`None`] shows Cloud.
    pub leader: Option<CharacterId>,
}

/// Retains mutable material instances until their actor hierarchy is removed.
#[derive(Component)]
pub(crate) struct ActorMaterials {
    /// Actor-owned handles, isolated from catalog aliases and other scenes.
    pub handles: Vec<Handle<ModelMaterial>>,
    /// Animated joint and material pairs used for world-space lighting updates.
    pub joints: Vec<(Entity, Handle<ModelMaterial>)>,
}

/// Holds registered geometry and animation assets for a model definition.
pub(crate) struct ModelAssets {
    /// Hierarchy offsets in Y-up model axes and native world units.
    pub skeleton: Skeleton,
    /// Joint index, mesh, and material for each rigid attachment.
    pub parts: Vec<(usize, Handle<Mesh>, Handle<ModelMaterial>)>,
    /// Animation graph shared by instances; owns its clip handles.
    pub graph: Handle<AnimationGraph>,
    /// Graph nodes in catalog animation order.
    pub nodes: Vec<AnimationNodeIndex>,
    /// Authored pose counts in catalog animation order.
    pub frames: Vec<usize>,
}
