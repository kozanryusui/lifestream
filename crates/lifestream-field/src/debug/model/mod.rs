//! Field-model entity debug menu state and controls live here.
//!
//! The module owns field-local selection and pinning for entities with an
//! assigned field model. Snapshot collection and UI construction stay in
//! sibling modules.

mod format;
mod snapshot;
pub(super) mod state;
mod ui;

use crate::FieldUpdate;
use crate::{
    field_running,
    map::jump::{self, FieldMapJumpStartedFrame},
    FieldFrameSystems, FieldPhase,
};
use lifestream_app::player_input::{DebugInput, FixedPlayerInput, InputButton, PlayerInput};

use bevy::prelude::*;

use self::{snapshot::ModelEntitySnapshotQueries, state::ModelEntityDebugDisplayState};
use super::entity_menu::EntityDebugDisplayState;

/// Plugin that registers the field-model entity debug menu.
pub(crate) struct FieldModelEntityDebugMenuPlugin;

impl Plugin for FieldModelEntityDebugMenuPlugin {
    /// Registers field-model debug state, controls, cleanup, and rendering.
    fn build(&self, app: &mut App) {
        app.init_resource::<ModelEntityDebugDisplayState>()
            .add_systems(OnEnter(FieldPhase::Load), model_entity_debug_reset_state)
            .add_systems(
                FixedUpdate,
                model_entity_debug_clear_for_map_jump
                    .after(jump::field_map_jump_apply_messages)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                model_entity_debug_handle_controls
                    .before(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (model_entity_debug_handle_toggle, model_entity_debug_render)
                    .chain()
                    .run_if(field_running),
            );
    }
}

/// Marker component for roots owned by the field-model entity debug menu.
#[derive(Component, Debug)]
pub(super) struct ModelEntityDebugUiRoot;

/// Resets field-model debug state when field data loads.
fn model_entity_debug_reset_state(mut state: ResMut<ModelEntityDebugDisplayState>) {
    *state = ModelEntityDebugDisplayState::default();
}

/// Clears field-model debug UI when a map jump starts.
fn model_entity_debug_clear_for_map_jump(
    mut commands: Commands,
    mut state: ResMut<ModelEntityDebugDisplayState>,
    started_frame: Res<FieldMapJumpStartedFrame>,
    roots: Query<Entity, With<ModelEntityDebugUiRoot>>,
) {
    if !started_frame.started {
        return;
    }
    *state = ModelEntityDebugDisplayState::default();
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }
}

/// Handles the F5 field-model debug toggle.
fn model_entity_debug_handle_toggle(
    input: Res<PlayerInput>,
    mut state: ResMut<ModelEntityDebugDisplayState>,
    mut vm_state: ResMut<EntityDebugDisplayState>,
) {
    if input.was_debug_pressed(DebugInput::ModelEntityMenu) {
        state.toggle_open();
        if state.is_open() {
            vm_state.close();
        }
    }
}

/// Handles fixed-frame selection and pin controls.
fn model_entity_debug_handle_controls(
    input: Res<FixedPlayerInput>,
    snapshots: ModelEntitySnapshotQueries,
    mut state: ResMut<ModelEntityDebugDisplayState>,
) {
    let snapshots = snapshots.collect();
    state.clamp_selection(snapshots.len());
    if state.is_open() {
        if input.was_pressed_or_repeated(InputButton::Up) {
            state.select_previous(snapshots.len());
        }
        if input.was_pressed_or_repeated(InputButton::Down) {
            state.select_next(snapshots.len());
        }
        if input.was_pressed(InputButton::Ok) {
            if let Some(snapshot) = snapshots.get(state.selected()) {
                state.toggle_pin(snapshot.model_id);
            }
        }
    }
}

/// Rebuilds field-model debug windows from current runtime state.
fn model_entity_debug_render(
    mut commands: Commands,
    mut state: ResMut<ModelEntityDebugDisplayState>,
    snapshots: ModelEntitySnapshotQueries,
    mut ui: lifestream_ui::LifestreamUi,
    roots: Query<Entity, With<ModelEntityDebugUiRoot>>,
) {
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }
    let snapshots = snapshots.collect();
    state.clamp_selection(snapshots.len());
    ui::render(&mut commands, &mut ui, &snapshots, &state);
}
