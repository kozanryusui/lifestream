//! Forwards menu feedback to the field.
//!
//! Script completion reaches the field VM and releases the field input of a
//! script-opened menu; the Continue reveal releases field input. The fixed pass runs after menu transitions advance; the Update
//! pass follows screen closure and browser reveal. Both passes drain the
//! messages, so each message applies once, in the first pass after it is written.

use bevy::prelude::*;
use lifestream_field::{input::FieldInputStatus, simulation::FieldSimulation};
use lifestream_menu::host::{ContinueRevealed, MenuCompleted};
use lifestream_vm_field::VmSignal;

/// Drains menu feedback after menu producers and before later scene consumers.
pub(super) fn apply(
    mut completed: ResMut<Messages<MenuCompleted>>,
    mut revealed: ResMut<Messages<ContinueRevealed>>,
    mut field_simulation: ResMut<FieldSimulation>,
    mut input: ResMut<FieldInputStatus>,
) {
    for MenuCompleted in completed.drain() {
        field_simulation.signal(VmSignal::MenuComplete);
        input.release_script_menu();
    }
    for ContinueRevealed in revealed.drain() {
        input.release_continue();
    }
}
