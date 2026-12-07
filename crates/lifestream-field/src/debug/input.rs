//! Field debug semantic input lives here.
//!
//! The module translates developer-facing semantic input into debug
//! visibility messages. It runs only while a field scene is ready so boot
//! screens and load transitions do not consume debug toggles.

use super::{tile_ids::BackgroundTileIdOverlayToggle, walkmesh::WalkmeshToggleVisibility};
use crate::FieldUpdate;
use crate::{
    background::{BackgroundToggleVisibility, FieldLayerType},
    field_running,
    triggers::{
        background::FieldBackgroundTriggerToggleVisibility, exit::FieldExitToggleVisibility,
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{DebugInput, PlayerInput};

use bevy::{ecs::message::MessageWriter, prelude::*};

/// Debug gil amount written by [`DebugInput::SetGil`].
const DEBUG_GIL_AMOUNT: u32 = 1_000_000;

/// Plugin that registers field debug input systems.
///
/// The plugin emits visibility-toggle messages during `Update` while
/// [`FieldPhase::Ready`] is active.
pub(crate) struct FieldDebugInputPlugin;

impl Plugin for FieldDebugInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FieldUpdate, field_debug_toggles.run_if(field_running));
    }
}

/// Emits debug visibility-toggle messages from semantic input.
///
/// The global input config owns the physical keyboard and gamepad bindings.
/// Consumers own the resulting visibility state.
fn field_debug_toggles(
    input: Res<PlayerInput>,
    mut walkmesh_messages: MessageWriter<WalkmeshToggleVisibility>,
    mut exit_messages: MessageWriter<FieldExitToggleVisibility>,
    mut trigger_messages: MessageWriter<FieldBackgroundTriggerToggleVisibility>,
    mut background_messages: MessageWriter<BackgroundToggleVisibility>,
    mut tile_id_overlay_messages: MessageWriter<BackgroundTileIdOverlayToggle>,
    mut field_memory: ResMut<GameMemory>,
) {
    if input.was_debug_pressed(DebugInput::Walkmesh) {
        walkmesh_messages.write(WalkmeshToggleVisibility);
    }
    if input.was_debug_pressed(DebugInput::Exits) {
        exit_messages.write(FieldExitToggleVisibility);
    }
    if input.was_debug_pressed(DebugInput::BackgroundTriggers) {
        trigger_messages.write(FieldBackgroundTriggerToggleVisibility);
    }
    if input.was_debug_pressed(DebugInput::BackgroundLayer) {
        background_messages.write(BackgroundToggleVisibility {
            layer: FieldLayerType::Background,
        });
    }
    if input.was_debug_pressed(DebugInput::FieldLayer1) {
        background_messages.write(BackgroundToggleVisibility {
            layer: FieldLayerType::Layer(1),
        });
    }
    if input.was_debug_pressed(DebugInput::FieldLayer2) {
        background_messages.write(BackgroundToggleVisibility {
            layer: FieldLayerType::Layer(2),
        });
    }
    if input.was_debug_pressed(DebugInput::FieldLayer3) {
        background_messages.write(BackgroundToggleVisibility {
            layer: FieldLayerType::Layer(3),
        });
    }
    if input.was_debug_pressed(DebugInput::TileIds) {
        tile_id_overlay_messages.write(BackgroundTileIdOverlayToggle);
    }
    if input.was_debug_pressed(DebugInput::SetGil) {
        field_memory.memory.set_gil(DEBUG_GIL_AMOUNT);
    }
}
