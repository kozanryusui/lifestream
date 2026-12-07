//! Native save browsing, activation, and Lifestream autosave persistence live here.
//!
//! The module owns scene activation, live-state capture and the `.las` file boundary.
//! Core owns native save-directory access and browser/service contracts.
//! Autosaves store [`lifestream_state::FF7MemorySnapshot`] and a field or world target.
//! Transition autosaves capture memory and placement after destination setup.
//! Files start with the `LIFESTREAM` magic and a little-endian format version
//! before the CBOR payload.

mod activation;
mod file;
mod load;
mod native_load;
mod native_write;
mod publication;
mod resources;
mod startup_field;
mod target;
mod write;

pub use lifestream_app::game::save::NativeSaveDirectory;
pub(crate) use lifestream_app::game::save::{
    NativeLoadOutcome, NativeLoadRequest, NativeWriteOutcome, NativeWriteRequest,
};
/// Supplies the executable-selected startup disc applied to game memory.
pub use lifestream_app::game::StartupDiscOverride;
pub use resources::{AutosaveFolder, LoadSavePath, StartupFieldLoad, StartupNativeLoad};
pub(crate) use write::FieldAutosavePending;

use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_field::field_running;
use lifestream_field::{map::jump::FieldMapJumpMessage, FieldFlushSystems, FieldPhase};
use lifestream_worldmap::{WorldEnterSystems, WorldPhase};

use bevy::prelude::*;

/// Registers native save requests and Lifestream autosave systems.
///
/// The plugin writes transition autosaves after destination gameplay starts. It loads
/// `--load-save <path>` after common UI resources are available.
/// Native writes capture paused field or world scenes after required data loads;
/// loads report destination outcomes. A failed destination scene ends the
/// pending native or startup load.
pub struct SavePlugin;

impl Plugin for SavePlugin {
    /// Registers save requests, startup routing, and scene-entry outcomes.
    fn build(&self, app: &mut App) {
        app.init_resource::<NativeSaveDirectory>()
            .add_message::<NativeLoadRequest>()
            .add_message::<NativeLoadOutcome>()
            .add_message::<NativeWriteRequest>()
            .add_message::<NativeWriteOutcome>()
            .add_systems(
                Update,
                native_write::write_native.run_if(in_state(AppState::Running)),
            )
            .add_systems(
                Update,
                (native_load::request_startup, native_load::load_native)
                    .chain()
                    .run_if(in_state(AppState::Running)),
            )
            .add_systems(
                OnEnter(WorldPhase::Ready),
                (
                    write::write_world_autosave,
                    load::finish_world,
                    native_load::finish_world,
                )
                    .chain()
                    .after(WorldEnterSystems::Activate),
            )
            .add_systems(
                OnEnter(WorldPhase::Failed),
                (load::finish_world, native_load::fail_world),
            )
            .add_systems(OnEnter(FieldPhase::Ready), write::write_field_autosave)
            .add_systems(OnEnter(FieldPhase::Failed), write::clear_field_autosave)
            .add_systems(OnEnter(FieldPhase::Ready), native_load::finish_native)
            .add_systems(OnEnter(FieldPhase::Failed), native_load::finish_native)
            .add_systems(
                OnEnter(AppState::LoadOptionalResources),
                load::save_load_startup_file.in_set(AppLoadSystems::OptionalResources),
            )
            .add_systems(OnEnter(FieldPhase::Ready), startup_field::finish)
            .add_systems(OnEnter(FieldPhase::Failed), startup_field::finish)
            .add_systems(
                FixedUpdate,
                write::mark_field_autosave
                    .after(FieldFlushSystems::VmApply)
                    .run_if(on_message::<FieldMapJumpMessage>)
                    .run_if(field_running),
            );
    }
}
