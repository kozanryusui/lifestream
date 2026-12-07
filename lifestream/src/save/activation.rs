//! Saved field activation enters the regular destination setup path.
//!
//! Startup autosaves and native Continue loads resolve their own targets before
//! entering this boundary. Field systems own initialization and placement.

use super::target::spawn_from_target;
use lifestream_app::vfs::VFS;
use lifestream_field::{
    data::{load_field, FieldDataTransforms},
    field_insert_loaded_data, FieldStart,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_state::{autosave::SaveTargetLocation, FF7Memory};

/// Prepares the saved field and optional candidate memory for initialization.
///
/// `current` is the active game memory; the field loads with `memory` when
/// it is present and with `current` otherwise.
pub(super) fn stage_saved_field(
    commands: &mut Commands,
    vfs: &VFS,
    target: &SaveTargetLocation,
    memory: Option<FF7Memory>,
    current: &FF7Memory,
    start: &mut FieldStart,
    transforms: &FieldDataTransforms,
) -> Result<()> {
    let loading = memory.as_ref().unwrap_or(current);
    let field = load_field(vfs, &target.target_field_name, loading, transforms)?;
    field_insert_loaded_data(commands, vfs, field, target.target_map_id, memory)?;
    if let Some(spawn) = spawn_from_target(target) {
        commands.insert_resource(spawn);
    }
    start.enter_load();
    Ok(())
}
