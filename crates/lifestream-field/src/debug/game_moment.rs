//! Game-moment debug display lives here.
//!
//! The module owns a field-local toggle for the game-moment overlay. It reads
//! [`lifestream_state::FF7Memory`] through the field memory resource and renders a
//! borderless UI window with the shared menu font.

use crate::FieldSceneEntity;
use crate::FieldUpdate;

use crate::{
    field_running,
    map::jump::{self, FieldMapJumpStartedFrame},
    FieldPhase,
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{DebugInput, PlayerInput};
use lifestream_ui::{
    resources::FontColor, window::UiWindowId, LifestreamUi, UiPointLowRes, UiRectLowRes, WindowMode,
};

use bevy::prelude::*;

/// Scale applied to game-moment debug text glyphs.
const GAME_MOMENT_TEXT_SCALE: f32 = 0.5;
/// Window X coordinate in logical UI pixels.
const WINDOW_X: i16 = 8;
/// Window Y coordinate in logical UI pixels.
const WINDOW_Y: i16 = 8;
/// Window width in logical UI pixels.
const WINDOW_WIDTH: u16 = 64;
/// Window height in logical UI pixels.
const WINDOW_HEIGHT: u16 = 18;
/// Horizontal text inset inside the window in logical UI pixels.
const TEXT_X: f32 = 6.0;
/// First line Y coordinate inside the window in logical UI pixels.
const TEXT_Y: f32 = 6.0;

/// Plugin that registers the game-moment debug display.
pub(crate) struct FieldGameMomentDebugPlugin;

impl Plugin for FieldGameMomentDebugPlugin {
    /// Registers toggle state, raw debug input handling, reset, and rendering systems.
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMomentDebugDisplayState>()
            .add_systems(OnEnter(FieldPhase::Load), game_moment_debug_reset_state)
            .add_systems(
                FixedUpdate,
                game_moment_debug_clear_for_map_jump
                    .after(jump::field_map_jump_apply_messages)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (game_moment_debug_handle_input, game_moment_debug_render)
                    .chain()
                    .run_if(field_running),
            );
    }
}

/// Field-local display state for the game-moment debug overlay.
///
/// [`game_moment_debug_handle_input`] produces the open state from raw debug
/// input. [`game_moment_debug_render`] consumes it during [`Update`].
/// The open state stays authoritative until the next `F7` press or field load.
#[derive(Resource, Debug, Default)]
struct GameMomentDebugDisplayState {
    /// Whether the game-moment window is open.
    open: bool,
}

impl GameMomentDebugDisplayState {
    /// Toggles the game-moment window open state.
    fn toggle_open(&mut self) {
        self.open = !self.open;
    }
}

/// Marker component for roots owned by the game-moment debug display.
#[derive(Component, Debug)]
struct GameMomentDebugUiRoot;

/// Resets game-moment debug state for a loaded field.
fn game_moment_debug_reset_state(mut state: ResMut<GameMomentDebugDisplayState>) {
    *state = GameMomentDebugDisplayState::default();
}

/// Clears game-moment debug UI and state when a map jump starts.
fn game_moment_debug_clear_for_map_jump(
    mut commands: Commands,
    mut state: ResMut<GameMomentDebugDisplayState>,
    started_frame: Res<FieldMapJumpStartedFrame>,
    roots: Query<Entity, With<GameMomentDebugUiRoot>>,
) {
    if !started_frame.started {
        return;
    }

    *state = GameMomentDebugDisplayState::default();
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }
}

/// Handles the debug command that toggles the game-moment display.
fn game_moment_debug_handle_input(
    input: Res<PlayerInput>,
    mut state: ResMut<GameMomentDebugDisplayState>,
) {
    if input.was_debug_pressed(DebugInput::GameMoment) {
        state.toggle_open();
    }
}

/// Rebuilds the visible game-moment debug window from current field memory.
fn game_moment_debug_render(
    mut commands: Commands,
    state: Res<GameMomentDebugDisplayState>,
    field_memory: Res<GameMemory>,
    mut ui: LifestreamUi,
    roots: Query<Entity, With<GameMomentDebugUiRoot>>,
) {
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }

    if !state.open {
        return;
    }

    let game_moment = field_memory.memory.game_moment();
    let surface = ui.spawn_window(
        &mut commands,
        UiWindowId::GameMomentDebug,
        UiRectLowRes::new(WINDOW_X, WINDOW_Y, WINDOW_WIDTH, WINDOW_HEIGHT),
        WindowMode::NoBorder,
        (GameMomentDebugUiRoot, FieldSceneEntity::new()),
    );

    let text = format!("GM: {}", game_moment);
    ui.label(
        &mut commands,
        &surface,
        &text,
        FontColor::White,
        UiPointLowRes::new(TEXT_X, TEXT_Y),
        1.0,
        GAME_MOMENT_TEXT_SCALE,
    );
}
