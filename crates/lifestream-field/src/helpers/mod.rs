//! Field helper overlay runtime lives here.
//!
//! The field helper overlay uses GUI atlas resources to draw player-facing
//! hints above the field scene. The display setting is a script variable in
//! game memory ([`FieldHelperDisplay`]): the player toggles it with Assist,
//! scripts can force it, and saves keep it. Helper entities and the other
//! script-controlled state are field-local and reset with the active scene.
//!
//! # Coordinate Space
//!
//! Exit and map-arrow source points use native field coordinates. Projection
//! converts them through [`FieldCamera`] into `320x224` render-viewport
//! pixels, subtracts the active camera-window center, then adds the field
//! render center. The render view covers frame rows `0..224`, so these
//! coordinates are frame coordinates. Helper quads render through the field UI
//! camera in logical frame pixels.

mod map_markers;
mod player_marker;

use crate::vm::FieldScript;
use crate::AddFieldMessage;
use crate::FieldUpdate;
use crate::{
    camera::position::camera_positioning_update_camera_window, field_running,
    input::FieldInputStatus, FieldDataLoadedSystems, FieldFrameSystems, FieldPhase,
};
use crate::{FieldApply, FieldApplySystems};
use lifestream_app::{
    game::GameMemory,
    player_input::{FixedPlayerInput, InputButton},
    scene::Scene,
};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_state::{FF7Memory, FieldHelperDisplay};
use lifestream_vm_field::{MapCommand, MapDisplayMode};

/// Message that updates script-owned helper overlay suppression.
#[derive(Message, Debug, Clone, Copy)]
pub(crate) struct FieldHelperScriptSuppressionMessage {
    /// Whether scripts suppress helper overlays.
    pub(crate) suppressed: bool,
}

/// Field-local helper runtime state.
///
/// Script and movie suppression reset with each loaded field. The animation
/// counter uses field frames and only advances while helpers are visible.
#[derive(Resource, Debug, Clone, Default)]
pub(crate) struct FieldHelperState {
    /// Whether script state suppresses helper overlays.
    script_helpers_suppressed: bool,
    /// Whether active movie playback suppresses helper overlays.
    movie_helpers_suppressed: bool,
    /// Map display mode that a script selected.
    map_display_mode: MapDisplayMode,
    /// Field-frame counter used for arrow animation.
    arrow_counter: u32,
}

impl FieldHelperState {
    /// Stores movie-owned helper overlay suppression.
    pub(crate) fn set_movie_helpers_suppressed(&mut self, suppressed: bool) {
        self.movie_helpers_suppressed = suppressed;
    }

    /// Returns whether helper overlays may draw for the current runtime state.
    ///
    /// The player setting draws only while scripts leave the player in
    /// control; the script-forced setting draws without that condition.
    pub(super) fn helpers_visible(
        &self,
        memory: &FF7Memory,
        input_status: &FieldInputStatus,
    ) -> bool {
        let displayed = match memory.field_helper_display() {
            FieldHelperDisplay::PlayerEnabled => input_status.movement_control_enabled(),
            FieldHelperDisplay::ScriptForced => true,
            FieldHelperDisplay::Hidden => false,
        };
        displayed
            && !self.script_helpers_suppressed
            && !self.movie_helpers_suppressed
            && !self.map_display_mode.suppresses_helpers()
    }
}

/// Plugin that registers field helper overlay resources and systems.
pub(crate) struct FieldHelperPlugin;

impl Plugin for FieldHelperPlugin {
    /// Registers field helper resources, messages, and render systems.
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldHelperState>()
            .add_field_message::<FieldHelperScriptSuppressionMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_helper_initialize_state.in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    player_marker::spawn_player_marker,
                    map_markers::spawn_map_markers,
                )
                    .in_set(FieldDataLoadedSystems::Presentation),
            )
            .add_systems(
                FieldApply,
                field_helper_apply_messages.in_set(FieldApplySystems::Apply),
            )
            .add_systems(
                FixedUpdate,
                (
                    field_helper_toggle_input,
                    map_markers::field_helper_advance_arrow_animation,
                )
                    .chain()
                    .in_set(FieldFrameSystems::Simulation)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (
                    player_marker::field_helper_update_player_marker,
                    map_markers::field_helper_update_arrows,
                )
                    .after(camera_positioning_update_camera_window)
                    .run_if(field_running),
            )
            .add_systems(OnExit(Scene::Field), field_helper_hide);
    }
}

/// Hides the hand cursor and the exit triangles when the field scene stops running.
///
/// Their UI plane stays active across scenes, and the update systems stop with
/// the field, so a battle or menu would otherwise keep the last visible helpers.
/// The update systems show them again after the field resumes.
fn field_helper_hide(
    mut helpers: Query<
        &mut Visibility,
        Or<(
            With<player_marker::FieldPlayerMarkerHelper>,
            With<map_markers::FieldArrowHelper>,
        )>,
    >,
) {
    for mut visibility in &mut helpers {
        *visibility = Visibility::Hidden;
    }
}

/// Initializes field-local helper state at the start of field setup.
fn field_helper_initialize_state(mut state: ResMut<FieldHelperState>) {
    *state = FieldHelperState::default();
}

/// Applies VM-driven helper messages to field-local helper state.
fn field_helper_apply_messages(
    mut suppression_messages: MessageReader<FieldHelperScriptSuppressionMessage>,
    mut map_display_messages: MessageReader<FieldScript<MapCommand>>,
    mut state: ResMut<FieldHelperState>,
) {
    for message in suppression_messages.read() {
        state.script_helpers_suppressed = message.suppressed;
    }

    for mode in map_display_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MapCommand::SetMapDisplayMode { mode } => Some(mode),
            _ => None,
        })
    {
        state.map_display_mode = *mode;
    }
}

/// Toggles the player's helper display setting from player input.
fn field_helper_toggle_input(
    input: Res<FixedPlayerInput>,
    input_status: Res<FieldInputStatus>,
    mut memory: ResMut<GameMemory>,
) {
    if !input_status.player_movement_allowed() {
        return;
    }

    if input.was_pressed(InputButton::Switch) {
        memory.memory.toggle_field_helper_display();
    }
}
