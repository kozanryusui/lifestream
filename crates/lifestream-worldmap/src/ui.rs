//! Runs the dialog host pipeline for world scenes.
//!
//! The pipeline runs in the late world phase: it accepts requests, grows and
//! shrinks windows, plays text with fixed input and retains the choice of a
//! closed window. Render updates interpolate the window size.

use crate::schedule::WorldFixedUpdate;
use crate::{world_scene_active, WorldDialog, WorldFrameSystems, WorldPhase, WorldSceneEntity};
use lifestream_ui::{
    dialog::{self, DialogHost, DialogWindow},
    text::stream,
};

use bevy::prelude::*;

/// Registers late fixed playback and render interpolation without activating a scene.
pub fn configure(app: &mut App) {
    app.add_systems(
        WorldFixedUpdate,
        (
            dialog::ui_advance_dialog_windows,
            retain_choice,
            dialog::ui_accept_dialog_requests,
            ApplyDeferred,
            scope_windows,
            stream::ui_spawn_pending_text,
            ApplyDeferred,
            stream::ui_stream_text,
        )
            .chain()
            .in_set(WorldFrameSystems::Late)
            .run_if(in_state(WorldPhase::Ready))
            .run_if(crate::simulation_running),
    )
    .add_systems(
        Update,
        dialog::ui_interpolate_dialog_reveal.run_if(world_scene_active),
    );
}

/// Gives new dialog windows the world scene cleanup marker.
fn scope_windows(mut commands: Commands, windows: Query<Entity, Added<DialogWindow>>) {
    for entity in &windows {
        commands.entity(entity).insert(WorldSceneEntity::new());
    }
}

/// Retains the selection of each closed choice window for script queries.
fn retain_choice(mut host: ResMut<DialogHost>, mut dialog: ResMut<WorldDialog>) {
    for closure in host.take_closures() {
        if let Some(selection) = closure.selection {
            dialog.choice = i32::from(selection);
        }
    }
}
