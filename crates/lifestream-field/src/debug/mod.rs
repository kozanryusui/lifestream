//! Field debugging visualization systems live here.
//!
//! The module owns runtime-only overlays that inspect field scene state.
//! Debug systems read resources and components owned by gameplay modules, draw
//! Bevy gizmos during render updates, and do not mutate simulation state.
//! The app adds [`FieldDebugPlugin`] only when the `--debug` flag is set.
//!
//! The plugin owns its input handling: open debug menus capture field player
//! input through [`FieldInputStatus`], and numpad input moves the rendered
//! camera window through [`FieldCameraWindow::view_offset`].

pub(crate) mod entity_menu;
pub(crate) mod game_moment;
pub(crate) mod input;
pub(crate) mod model;
pub(crate) mod probe;
pub(crate) mod tile_ids;
pub(crate) mod triggers;
pub(crate) mod walkmesh;

use crate::FieldUpdate;
use crate::{
    camera::position::{self, FieldCameraWindow},
    field_running,
    input::FieldInputStatus,
    FieldFrameSystems,
};
use lifestream_app::player_input::{DebugInput, PlayerInput};

use bevy::prelude::*;

use entity_menu::EntityDebugDisplayState;
use model::state::ModelEntityDebugDisplayState;

/// Camera window offset step in logical field pixels.
const CAMERA_OFFSET_STEP: f32 = 16.0;

/// Message that toggles field walkmesh and trigger debug visibility.
pub use walkmesh::WalkmeshToggleVisibility;

/// Plugin that registers field debug visualization state and systems.
///
/// The plugin installs semantic debug input, the entity and model menus,
/// walkmesh, trigger and tile ID overlays, the menu input capture, and the
/// camera window offset input. It reads field resources and components to
/// draw Bevy gizmos during `Update`.
pub struct FieldDebugPlugin;

impl Plugin for FieldDebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            debug_menu_capture_input
                .before(FieldFrameSystems::InputArbitration)
                .run_if(field_running),
        )
        .add_systems(
            FieldUpdate,
            (
                debug_menu_capture_input,
                camera_debug_offset_input.before(position::camera_positioning_update_camera_window),
            )
                .run_if(field_running),
        )
        .add_plugins(input::FieldDebugInputPlugin)
        .add_plugins(entity_menu::FieldEntityDebugMenuPlugin)
        .add_plugins(model::FieldModelEntityDebugMenuPlugin)
        .add_plugins(game_moment::FieldGameMomentDebugPlugin)
        .add_plugins(probe::FieldMovementProbeDebugPlugin)
        .add_plugins(tile_ids::FieldTileIdOverlayPlugin)
        .add_plugins(walkmesh::FieldWalkmeshDebugPlugin)
        .add_plugins(triggers::FieldTriggerDebugPlugin);
    }
}

/// Captures field player input while the entity or model debug menu is open.
///
/// Runs in `FixedUpdate` before field input arbitration and in `Update`, so
/// gameplay input consumers see the capture in the frame the menu opens.
fn debug_menu_capture_input(
    entity_menu: Res<EntityDebugDisplayState>,
    model_menu: Res<ModelEntityDebugDisplayState>,
    mut input_status: ResMut<FieldInputStatus>,
) {
    input_status.set_debug_menu_capture(entity_menu.open || model_menu.is_open());
}

/// Applies developer camera-window offset input during render updates.
///
/// Numpad keys move the rendered camera window in 16 logical field-pixel
/// steps. The offset is not written into the authoritative camera focus, so
/// follow targets, clamping, and scripted scroll completion continue to use
/// [`FieldCameraWindow::x`] and [`FieldCameraWindow::y`].
fn camera_debug_offset_input(
    input: Res<PlayerInput>,
    mut camera_window: ResMut<FieldCameraWindow>,
) {
    if input.was_debug_pressed(DebugInput::CameraOffsetReset) {
        camera_window.view_offset = Vec2::ZERO;
        return;
    }

    let mut offset_delta = Vec2::ZERO;
    if input.was_debug_pressed(DebugInput::CameraOffsetUp) {
        offset_delta.y -= CAMERA_OFFSET_STEP;
    }
    if input.was_debug_pressed(DebugInput::CameraOffsetDown) {
        offset_delta.y += CAMERA_OFFSET_STEP;
    }
    if input.was_debug_pressed(DebugInput::CameraOffsetLeft) {
        offset_delta.x -= CAMERA_OFFSET_STEP;
    }
    if input.was_debug_pressed(DebugInput::CameraOffsetRight) {
        offset_delta.x += CAMERA_OFFSET_STEP;
    }

    camera_window.view_offset += offset_delta;
}
