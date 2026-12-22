//! Prepares field startup while an outgoing world scene still owns gameplay.
//!
//! The destination archive, script arena, model assets, and placement are checked
//! before exit scripts run. Startup initializes against the captured world
//! memory before scene ownership changes.

use super::{
    data::{load_field, FieldDataTransforms, LoadedField},
    map::{
        jump::{FieldMapJumpPlacement, FieldMapJumpSpawn},
        FieldMapList,
    },
    model::{self, FieldModelPayload},
    vm::ReadyFieldVm,
    Field,
};
use lifestream_app::game::GameRandom;
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::world::WorldFieldPlacement;
use lifestream_state::FF7Memory;
use lifestream_vm_field::{FieldRotation, FieldVM, ScriptAnswers, UninitializedFieldVM};
use rand::RngExt;

/// Retains validated destination resources until exit scripts and snapshot capture finish.
pub struct WorldFieldEntry {
    /// Destination archive for the field content pass.
    field: LoadedField,
    /// Parsed destination script arena before its init pass.
    vm: UninitializedFieldVM,
    /// Model buffers validated against the destination archive.
    models: Vec<FieldModelPayload>,
    /// Native table placement applied after field init scripts.
    spawn: FieldMapJumpSpawn,
}

/// Validates a world table destination before requesting interpreter exit.
pub fn prepare(
    vfs: &VFS,
    map_list: &FieldMapList,
    placement: &WorldFieldPlacement,
    memory: &FF7Memory,
    transforms: &FieldDataTransforms,
) -> Result<WorldFieldEntry> {
    let name = map_list
        .field_name_for_map_id(placement.field)
        .map_err(|error| anyhow!("{error}"))?;
    let field = load_field(vfs, &name, memory, transforms)?;
    let triangle = field
        .fld
        .walkmesh
        .get(usize::from(placement.triangle))
        .with_context(|| format!("field {name} lacks triangle {}", placement.triangle))?;
    let vertices = &triangle.area.vertices;
    let ax = i32::from(vertices[1].x) - i32::from(vertices[0].x);
    let ay = i32::from(vertices[1].y) - i32::from(vertices[0].y);
    let bx = i32::from(vertices[2].x) - i32::from(vertices[1].x);
    let by = i32::from(vertices[2].y) - i32::from(vertices[1].y);
    ensure!(
        i64::from(ax) * i64::from(by) != i64::from(ay) * i64::from(bx),
        "field {name} triangle {} cannot project field X/Y to Z",
        placement.triangle
    );
    let vm = FieldVM::from_field(&field.fld, placement.field)?;
    let models = model::prepare_field_models(vfs, &field.fld, &field.cast)?;
    Ok(WorldFieldEntry {
        field,
        vm,
        models,
        spawn: FieldMapJumpSpawn {
            x: placement.x,
            y: placement.y,
            walkmesh: placement.triangle,
            direction: FieldRotation::from_raw(placement.facing),
            placement: FieldMapJumpPlacement::Always,
        },
    })
}

/// Initializes the destination against captured world memory and stages field startup.
/// A failure stops the handoff before scene ownership changes. `random`
/// seeds the field scripts' random generator; `script_answers` answers the
/// `QUERY` opcodes of the init scripts.
pub fn accept(
    entry: WorldFieldEntry,
    memory: &mut FF7Memory,
    commands: &mut Commands,
    random: &mut GameRandom,
    script_answers: ScriptAnswers,
) -> Result<()> {
    // A field entered from the world map starts without a music lock.
    let (vm, calls) = entry
        .vm
        .init(memory, false, random.rng.random(), script_answers)?;
    commands.insert_resource(ReadyFieldVm {
        vm: Some(vm),
        calls,
    });
    commands.insert_resource(Field {
        fld: entry.field.fld,
        models: entry.models,
        cast: entry.field.cast,
    });
    commands.insert_resource(entry.spawn);
    Ok(())
}
