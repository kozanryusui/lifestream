//! Startup field and world autosave loading systems.
//!
//! The startup loader consumes `--field <FIELD>` and `--load-save <path>`
//! after common UI resources are available. Saved memory enters [`GameMemory`]
//! before a field or world destination initializes. An explicit field overrides
//! the autosave destination after its memory is installed.

use super::activation::stage_saved_field;
use super::file::load_autosave_file;
use super::resources::{LoadSavePath, StartupFieldLoad};
use super::startup_field::load_startup_field;
use lifestream_app::game::GameMemory;
use lifestream_app::game::StartupDiscOverride;
use lifestream_app::vfs::VFS;
use lifestream_field::{data::FieldDataTransforms, map::FieldMapList, FieldStart};
use lifestream_worldmap::WorldArrival;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_app::game::save::localize_loaded_save;
use lifestream_app::scene::{Scene, SceneRequest};
use lifestream_localization::Localization;
use lifestream_state::autosave::{AutosaveFile, AutosaveTarget};
use log::{error, info};

/// Marks startup setup until the selected scene initializes.
#[derive(Resource)]
pub(super) struct StartupLoadPending;

/// Identifies the scene staged by an optional startup request.
enum StartupDestination {
    /// Field archive selected for the first gameplay scene.
    Field(String),
    /// World scene awaiting initialization after its handoff request.
    World,
}

/// Stages the requested startup scene after VFS and UI resources are available.
pub(super) fn save_load_startup_file(
    mut commands: Commands,
    load_path: Option<Res<LoadSavePath>>,
    startup_field: Option<Res<StartupFieldLoad>>,
    startup_disc: Option<Res<StartupDiscOverride>>,
    vfs: Res<VFS>,
    map_list: Res<FieldMapList>,
    transforms: Res<FieldDataTransforms>,
    field_memory: ResMut<GameMemory>,
    localization: Res<Localization>,
    mut scene_writers: ParamSet<(FieldStart, MessageWriter<SceneRequest>)>,
) {
    if load_path.is_none() && startup_field.is_none() {
        return;
    }

    let result = match load_path {
        Some(load_path) => load_autosave_file(&load_path.path).and_then(|save| {
            stage_autosave_scene(
                &mut commands,
                save,
                &vfs,
                &map_list,
                &transforms,
                field_memory,
                &localization,
                &mut scene_writers.p0(),
                startup_field.as_deref(),
                match &startup_disc {
                    Some(startup_disc) => Some(&**startup_disc),
                    None => None,
                },
            )
        }),
        None => {
            let Some(startup_field) = startup_field else {
                return;
            };
            load_startup_field(
                &mut commands,
                &vfs,
                &map_list,
                &startup_field,
                &mut scene_writers.p0(),
                &field_memory.memory,
                &transforms,
            )
            .map(StartupDestination::Field)
        }
    };

    match result {
        Ok(StartupDestination::Field(target_field_name)) => {
            commands.insert_resource(StartupLoadPending);
            info!("Loaded startup field {}", target_field_name);
        }
        Ok(StartupDestination::World) => {
            commands.insert_resource(StartupLoadPending);
            info!("Staged startup world autosave");
        }
        Err(error) => {
            error!("Failed to load startup destination: {}", error);
            scene_writers.p1().write(SceneRequest::Goto(Scene::Title));
        }
    }
}

/// Installs autosave memory before requesting the saved destination.
fn stage_autosave_scene(
    commands: &mut Commands,
    save: AutosaveFile,
    vfs: &VFS,
    map_list: &FieldMapList,
    transforms: &FieldDataTransforms,
    mut field_memory: ResMut<GameMemory>,
    localization: &Localization,
    start: &mut FieldStart,
    startup_field: Option<&StartupFieldLoad>,
    startup_disc: Option<&StartupDiscOverride>,
) -> Result<StartupDestination> {
    let mut memory = field_memory.memory.clone();
    memory.apply_snapshot(save.memory);
    if localize_loaded_save(&mut memory, &field_memory.initial_memory, localization) {
        info!("Reset the names of a save with another text encoding");
    }
    memory.prepare_for_gameplay()?;
    if let Some(startup_disc) = startup_disc {
        memory.set_disk(startup_disc.disc);
    }
    field_memory.replace_memory(memory);

    if let Some(startup_field) = startup_field {
        return load_startup_field(
            commands,
            vfs,
            map_list,
            startup_field,
            start,
            &field_memory.memory,
            transforms,
        )
        .map(StartupDestination::Field);
    }

    match save.target {
        AutosaveTarget::Field(target) => {
            stage_saved_field(
                commands,
                vfs,
                &target,
                None,
                &field_memory.memory,
                start,
                transforms,
            )?;
            Ok(StartupDestination::Field(target.target_field_name))
        }
        AutosaveTarget::WorldResume { selection } => {
            commands.insert_resource(WorldArrival::Resume { selection });
            Ok(StartupDestination::World)
        }
        AutosaveTarget::WorldFieldArrival { destination } => {
            commands.insert_resource(WorldArrival::Field { destination });
            Ok(StartupDestination::World)
        }
    }
}

/// Releases a staged startup load when world gameplay starts or the world fails.
pub(super) fn finish_world(mut commands: Commands, pending: Option<Res<StartupLoadPending>>) {
    if pending.is_some() {
        commands.remove_resource::<StartupLoadPending>();
    }
}
