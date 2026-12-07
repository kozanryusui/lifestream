//! Field-specific player-control reset behavior lives here.

use crate::{command::MovementCommand, host::FieldHost, runtime::FieldRuntime};

/// Initializes the first-tick movement-control reset latch for a loaded field id.
pub(crate) fn initialize(current_field_id: u16, runtime: &mut FieldRuntime) {
    runtime.set_first_tick_movement_control_reset_pending(current_field_id == 0x0A9);
}

/// Restores movement control after the first regular `"sbwy4_6"` VM tick.
pub(crate) fn apply_after_tick(runtime: &mut FieldRuntime, host: &mut dyn FieldHost) {
    if !runtime.take_first_tick_movement_control_reset_pending() {
        return;
    }

    runtime.apply_user_control(true);
    host.movement(MovementCommand::MovementControl { enabled: true });
}
