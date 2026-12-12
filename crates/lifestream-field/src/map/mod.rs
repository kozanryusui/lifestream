//! Field map systems for walkmesh data and map transitions.
//!
//! The module owns systems whose source data comes from the FLD map and
//! navigation sections. [`walkmesh`] builds the field navigation geometry.
//! [`jump`] resolves map-jump requests, holds the active scene in
//! [`FieldPhase::Paused`] while the transition fade-out runs, and applies
//! optional destination spawn placement during field load. [`minigame`] hands
//! the field over to a minigame scene.

use crate::AddFieldMessage;
use crate::{movie::FieldMovieSystems, FieldFrameSystems, FieldPhase};
use crate::{FieldApply, FieldApplySystems};
use lifestream_app::game::entrance::WorldEntranceShuffle;
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS;
use lifestream_ui::fade::FadeSystems;

use bevy::prelude::*;
use lifestream_app::scene::FieldScene;
use lifestream_formats::MapList;

pub mod jump;
pub mod minigame;
pub mod walkmesh;

/// Stores the field names indexed by map id.
///
/// The loader converts the `maplist` table into this resource before
/// gameplay systems resolve map-jump targets. Entries are indexed by the raw
/// map id carried by map-jump requests.
#[derive(Resource, Debug, Clone)]
pub struct FieldMapList {
    /// Field names indexed by raw map id.
    fields: Vec<String>,
}

impl FieldMapList {
    /// Builds the engine map-list resource from field data.
    pub(crate) fn from_map_list(map_list: MapList) -> Self {
        Self {
            fields: map_list.fields,
        }
    }

    /// Resolves a raw map id to an owned field archive name.
    pub fn field_name_for_map_id(&self, map_id: u16) -> Result<String> {
        let Some(field_name) = self.fields.get(usize::from(map_id)) else {
            return Err(format!("MapJump target map id {map_id} is not present in maplist").into());
        };

        Ok(field_name.clone())
    }

    /// Resolves a field archive name to its raw map id.
    pub fn map_id_for_field_name(&self, field_name: &str) -> Result<u16> {
        let Some(index) = self.fields.iter().position(|name| name == field_name) else {
            return Err(format!("field {field_name} is not present in maplist").into());
        };
        let Ok(map_id) = u16::try_from(index) else {
            return Err(format!(
                "field {field_name} has maplist index {index}, which is outside u16"
            )
            .into());
        };

        Ok(map_id)
    }
}

/// Registers map-list loading.
///
/// Standalone field loaders can install this plugin without registering
/// map-jump transition systems that depend on the field fade and movement
/// plugins.
pub struct FieldMapListPlugin;

impl Plugin for FieldMapListPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::LoadRequiredResources),
            field_map_load_map_list.in_set(AppLoadSystems::RequiredResources),
        );
    }
}

/// Registers map-list loading and map-jump transition systems.
///
/// The plugin loads [`FieldMapList`] when the VFS becomes available, registers
/// [`jump::FieldMapJumpMessage`], and runs the accepted map-jump transition
/// systems in the fixed field frame.
pub struct FieldMapPlugin;

impl Plugin for FieldMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FieldMapListPlugin)
            .init_resource::<jump::FieldMapJumpStartedFrame>()
            .init_resource::<WorldEntranceShuffle>()
            .add_field_message::<jump::FieldMapJumpMessage>()
            .add_field_message::<minigame::FieldMinigameMessage>()
            .add_systems(
                FieldApply,
                minigame::field_minigame_apply_messages
                    .in_set(FieldApplySystems::Apply)
                    .before(jump::field_map_jump_apply_messages)
                    .run_if(in_state(FieldPhase::Ready)),
            )
            .add_systems(
                FieldApply,
                jump::field_map_jump_reset_started_frame
                    .in_set(FieldApplySystems::Apply)
                    .before(jump::field_map_jump_apply_messages)
                    .run_if(in_state(FieldPhase::Ready)),
            )
            .add_systems(
                FieldApply,
                jump::field_map_jump_apply_messages
                    .in_set(FieldApplySystems::Apply)
                    .before(FieldMovieSystems::Cleanup)
                    .run_if(in_state(FieldPhase::Ready)),
            )
            .add_systems(
                FixedUpdate,
                jump::field_map_jump_complete_pending
                    .in_set(FieldFrameSystems::StateUpdate)
                    .after(FadeSystems::FinalizeCompletion)
                    .run_if(in_state(FieldPhase::Paused)),
            )
            .add_systems(
                OnEnter(FieldPhase::Exit),
                jump::field_map_jump_finalize_cleanup,
            )
            .add_systems(OnExit(FieldScene), jump::field_release_handoff);
    }
}

/// Loads the field map-list resource once the VFS becomes available.
fn field_map_load_map_list(mut commands: Commands, vfs_res: Res<VFS>) -> Result {
    let map_list = vfs_res.get_parsed::<MapList>("ff7/data/field/maplist")?;
    commands.insert_resource(FieldMapList::from_map_list(map_list));
    Ok(())
}
