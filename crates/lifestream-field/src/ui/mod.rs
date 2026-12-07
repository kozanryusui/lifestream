//! Connects field lifecycle and VM completion to common UI rendering.
//!
//! The dialog host pipeline runs on the fixed tick in two parts. After the
//! VM tick applied its commands, window configuration and requests are
//! accepted, so a new window shows its first size step in the request tick.
//! Before the VM tick, a requested window reset, text playback, the
//! grow/shrink step and closure reports run, so a closure reaches the script
//! in the tick in which the window frees, as the original steps windows inside
//! the script pass.
//! Update interpolates the window size and processes clock and counter content.
//!
//! Field windows draw on the field UI camera, which stays on while a battle
//! suspends the field, so the windows hide while a battle is the active scene.
//! A field countdown clock window would otherwise show next to the battle
//! countdown.

mod request;
pub use request::{FieldCreditsRequest, FieldMenuRequest, FieldTutorialRequest};

mod fade;

use crate::FieldUpdate;
use crate::{
    field_running, input::FieldInputStatus, simulation::FieldSimulation, vm::FieldVmResource,
    FieldDataLoadedSystems, FieldFlushSystems, FieldFrameSystems, FieldPhase, FieldSceneEntity,
};
use lifestream_app::{game::GameMemory, state::AppState};
use lifestream_ui::{
    clock,
    dialog::{self, DialogHost, DialogPlane, FieldDialogText},
    resources::GuiResources,
    settings,
    text::stream,
};

use bevy::prelude::*;
use lifestream_vm_field::{AskSelection, VmSignal};

/// Registers the field dialog pipeline, clock content and the dialog reset at field load.
pub(super) fn configure(app: &mut App) {
    app.add_message::<FieldMenuRequest>()
        .add_message::<FieldTutorialRequest>()
        .add_message::<FieldCreditsRequest>();
    fade::configure(app);
    app.add_systems(
        OnEnter(FieldPhase::Load),
        reset_dialogs.in_set(FieldDataLoadedSystems::ClearTransient),
    )
    .add_systems(
        FixedUpdate,
        (
            dialog::ui_apply_dialog_config,
            dialog::ui_accept_dialog_requests,
            ApplyDeferred,
            scope_dialogs,
        )
            .chain()
            .after(FieldFlushSystems::VmApply)
            .before(FieldFrameSystems::Simulation)
            .run_if(field_running),
    )
    .add_systems(
        FixedUpdate,
        (
            dialog::ui_reset_dialog_windows,
            publish_dialog_input,
            settings::apply_text_speed,
            stream::ui_spawn_pending_text,
            ApplyDeferred,
            stream::ui_stream_text,
            ApplyDeferred,
            dialog::ui_advance_dialog_windows,
            signal_closures,
        )
            .chain()
            .in_set(FieldFrameSystems::StateUpdate)
            .run_if(field_running),
    )
    .add_systems(
        FieldUpdate,
        (
            publish_clock,
            dialog::ui_interpolate_dialog_reveal,
            clock::ui_handle_clock_requests,
            ApplyDeferred,
            clock::ui_update_clock_windows,
            clock::ui_update_number_windows,
        )
            .chain()
            .run_if(field_running)
            .run_if(in_state(AppState::Running)),
    );
}

/// Resets the dialog host for the field, including its queued clock requests.
///
/// Runs before the init script calls replay, so the new field starts from
/// default window geometry, mode and input flags. Windows of the previous
/// field leave with its scene cleanup. It records the text state that the field's
/// dialogs use after a language change.
fn reset_dialogs(mut host: ResMut<DialogHost>, gui: Res<GuiResources>, memory: Res<GameMemory>) {
    host.reset(DialogPlane::Field);
    host.field_text = Some(FieldDialogText::record(&gui, &memory.memory));
}

/// Publishes the field's dialog input permission before text playback.
fn publish_dialog_input(
    input: Res<FieldInputStatus>,
    mut policy: ResMut<stream::DialogInputPolicy>,
) {
    policy.allowed = input.dialog_input_allowed();
}

/// Publishes the countdown timer before clock content updates.
///
/// Only a changed timer is written, because clock glyphs rebuild their meshes
/// when [`clock::ClockTimer`] changes.
fn publish_clock(vm: Res<FieldVmResource>, mut clock: ResMut<clock::ClockTimer>) {
    if clock.timer != *vm.countdown_timer() {
        clock.timer = *vm.countdown_timer();
    }
}

/// Gives new dialog windows the field scene cleanup marker.
fn scope_dialogs(mut commands: Commands, dialogs: Query<Entity, Added<dialog::DialogWindow>>) {
    for entity in &dialogs {
        commands.entity(entity).insert(FieldSceneEntity::new());
    }
}

/// Reports closed windows to the VM: choices with their selection, other windows as closed.
///
/// Windows that a reset removed are reported as reset, so their waiting
/// scripts show the text again.
fn signal_closures(mut host: ResMut<DialogHost>, mut simulation: ResMut<FieldSimulation>) {
    for window in host.take_reset_windows() {
        simulation.signal(VmSignal::WindowReset(window));
    }
    for closure in host.take_closures() {
        simulation.signal(match closure.selection {
            Some(selection) => VmSignal::AskSelection(AskSelection {
                window: closure.window,
                selection,
            }),
            None => VmSignal::DialogClosed(closure.window),
        });
    }
}
