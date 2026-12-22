//! Stages explicit startup fields and completes their initialization.
//!
//! Saved field targets use the same setup path. Field load failure releases
//! staged resources; the scene director returns to the title screen.

use super::{load::StartupLoadPending, resources::StartupFieldLoad};
use lifestream_app::vfs::VFS;
use lifestream_field::{
    data::{load_field, FieldDataTransforms},
    field_insert_loaded_data,
    map::{
        jump::{field_map_jump_spawn_from_walkmesh_center, FieldMapJumpSpawn},
        FieldMapList,
    },
    Field, FieldPhase, FieldStart,
};

use anyhow::{anyhow, Result};
use bevy::prelude::*;
use lifestream_state::FF7Memory;

/// Loads a command-line field and creates its generated startup spawn.
pub(super) fn load_startup_field(
    commands: &mut Commands,
    vfs: &VFS,
    map_list: &FieldMapList,
    startup_field: &StartupFieldLoad,
    start: &mut FieldStart,
    memory: &FF7Memory,
    transforms: &FieldDataTransforms,
) -> Result<String> {
    let field = load_field(vfs, &startup_field.field_name, memory, transforms)?;
    let spawn = field_map_jump_spawn_from_walkmesh_center(
        &startup_field.field_name,
        &field.fld,
        startup_field.walkmesh,
    );

    let map_id = map_list
        .map_id_for_field_name(&startup_field.field_name)
        .map_err(|error| {
            anyhow!(
                "failed to prepare startup field {}: {}",
                startup_field.field_name,
                error
            )
        })?;
    field_insert_loaded_data(commands, vfs, field, map_id, None)?;
    if let Some(spawn) = spawn {
        commands.insert_resource(spawn);
    }
    start.enter_load();

    Ok(startup_field.field_name.clone())
}

/// Ends field startup loading or releases the staged resources after initialization failure.
pub(super) fn finish(
    mut commands: Commands,
    pending: Option<Res<StartupLoadPending>>,
    state: Option<Res<State<FieldPhase>>>,
) {
    if pending.is_none() {
        return;
    }
    commands.remove_resource::<StartupLoadPending>();
    if state
        .as_ref()
        .is_some_and(|state| *state.get() == FieldPhase::Failed)
    {
        commands.remove_resource::<Field>();
        commands.remove_resource::<FieldMapJumpSpawn>();
    }
}
